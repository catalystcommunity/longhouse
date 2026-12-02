#!/bin/sh
set -e

SEMVER_TAGS_VERSION="v0.4.0"
GHCLI_VERSION="2.63.2"

# Script is invoked from the repo root (by the release job).
#
# Run-local parity: SKIP_GITHUB=true skips the version-bump push and the
# `gh release create` step; on-disk file edits + binary build still run, so
# the release flow is exercisable end-to-end against a working tree without
# publishing anything. The release job auto-enables this when invoked under
# `reactorcide run-local` (REACTORCIDE_WORKER_MODE=local).
if [ "${REACTORCIDE_WORKER_MODE:-remote}" = "local" ] && [ -z "${SKIP_GITHUB:-}" ]; then
  echo "=== run-local detected: SKIP_GITHUB=true ==="
  SKIP_GITHUB=true
fi

# -------------------------------------------------------------------
# Use the tested merge revision and grant Git writes to the release job.
if [ "${SKIP_GITHUB:-false}" != true ]; then
  . "$(dirname "$0")/release-git.sh"
  prepare_release_git
fi

# 1. Install semver-tags
# -------------------------------------------------------------------
echo "=== Installing semver-tags ${SEMVER_TAGS_VERSION} ==="
curl -fsSL "https://github.com/catalystcommunity/semver-tags/releases/download/${SEMVER_TAGS_VERSION}/semver-tags.tar.gz" \
  -o /tmp/semver-tags.tar.gz
tar -xzf /tmp/semver-tags.tar.gz -C /tmp
chmod +x /tmp/semver-tags
export PATH="/tmp:$PATH"

# -------------------------------------------------------------------
# 2. Determine version bump from conventional commits
# -------------------------------------------------------------------
if [ -n "${existing_tag:-}" ]; then
    NEW_TAG=$existing_tag
else
    semver-tags run --dry_run --output_json > /tmp/semver-output.txt
    NEW_TAG=$(python3 - /tmp/semver-output.txt <<'END_PLAN'
import json
import re
import sys
from pathlib import Path

lines = Path(sys.argv[1]).read_text().splitlines()
plan = json.loads(lines[-1])
if plan["New_release_published"] == "true":
    tag = plan["New_release_git_tag"]
    if not re.fullmatch(r"v[0-9]+\.[0-9]+\.[0-9]+", tag):
        raise SystemExit("Unexpected release tag")
    print(tag)
END_PLAN
)
fi
if [ -z "$NEW_TAG" ]; then
    echo "No new release needed."
    exit 0
fi
VERSION="${NEW_TAG#v}"

# -------------------------------------------------------------------
# 3. Update versioned files
# -------------------------------------------------------------------
echo "=== Updating versioned files to ${VERSION} ==="
sed -i "s/^version: .*/version: ${VERSION}/" helm_chart/Chart.yaml
sed -i "s/^appVersion: .*/appVersion: \"${VERSION}\"/" helm_chart/Chart.yaml
echo "${VERSION}" > version/VERSION.txt
# What `longhouse --version` prints. Kept in step with VERSION.txt here because
# the api is its own Go module and cannot embed a file outside its own tree.
sed -i "s/^const version = .*/const version = \"${VERSION}\"/" api/cmd/cli.go

# Commit the version bump (push requires the VCSStar writer — CI only).
# Auth was already configured at the top of the script.
if [ "${SKIP_GITHUB:-false}" = "true" ]; then
  echo "=== SKIP_GITHUB=true: skipping version-bump commit and push ==="
else
  git add helm_chart/Chart.yaml version/VERSION.txt api/cmd/cli.go
  if git diff --cached --quiet; then
    echo "No version changes to commit"
  else
    git commit -m "ci: bump version to ${VERSION}"
  fi
  if [ -z "${existing_tag:-}" ]; then
    git push --atomic origin HEAD:refs/heads/main "$REACTORCIDE_SHA:refs/tags/$NEW_TAG"
  fi
fi

# -------------------------------------------------------------------
# 4. Build the release binaries
# -------------------------------------------------------------------
# Only the API ships as a binary. The web tier is the Zest SPA (webapp/),
# released as a container image by the web-build-and-deploy job, not a tarball.
echo "=== Building longhouse binaries ==="

export HOME="${HOME:-/tmp/home}"
if [ -x /usr/local/go/bin/go ]; then
  export GOROOT="/usr/local/go"
  export PATH="${GOROOT}/bin:${PATH}"
fi
export GOPATH="${HOME}/go"
export GOMODCACHE="${GOPATH}/pkg/mod"
export GOCACHE="${HOME}/.cache/go-build"
mkdir -p "${GOMODCACHE}" "${GOCACHE}"
go version

cd api
go build -o /tmp/longhouse .
cd ..

RELEASE_DIR="/tmp/release"
mkdir -p "${RELEASE_DIR}"

tar -czf "${RELEASE_DIR}/longhouse-api-${VERSION}-linux-amd64.tar.gz" -C /tmp longhouse

# -------------------------------------------------------------------
# 5. Install gh CLI and create GitHub release
# -------------------------------------------------------------------
if [ "${SKIP_GITHUB:-false}" = "true" ]; then
  echo "=== SKIP_GITHUB=true: skipping GitHub release create ==="
  echo "=== Built artifacts left in ${RELEASE_DIR} for inspection ==="
else
  echo "=== Creating GitHub release ==="
  curl -fsSL "https://github.com/cli/cli/releases/download/v${GHCLI_VERSION}/gh_${GHCLI_VERSION}_linux_amd64.tar.gz" -o /tmp/gh.tar.gz
  tar -xzf /tmp/gh.tar.gz -C /tmp
  export PATH="/tmp/gh_${GHCLI_VERSION}_linux_amd64/bin:$PATH"

  wait_for_github_tag "$NEW_TAG"
  GH_TOKEN="$GITHUB_PAT" publish_github_assets "$NEW_TAG" "$RELEASE_DIR"/*

  echo "=== Released ${NEW_TAG} ==="
fi
