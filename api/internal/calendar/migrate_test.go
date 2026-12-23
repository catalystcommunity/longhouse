package calendar

import (
	"context"
	"errors"
	"os"
	"path/filepath"
	"reflect"
	"testing"
	"time"

	rp "github.com/catalystcommunity/linkkeys/sdks/regular-rp/go"
	lk "github.com/catalystcommunity/linkkeys/sdks/regular-rp/go/generated"
)

// A stopped migration must continue with the same new keys, and the file must
// keep every key until the home domain has accepted all of the changes.
func TestMigrateKeysContinuesAfterFailure(t *testing.T) {
	if !rp.ClassicalAcceptedAt(time.Now()) {
		t.Skip("Ed25519 quorum signatures are refused after the classical sunset")
	}
	keys, response := applicationKeysFixture(t)
	path := filepath.Join(t.TempDir(), "keys.json")
	if err := writeNewKeysFile(path, keys); err != nil {
		t.Fatal(err)
	}
	if classical, err := PrepareMigration(path); err != nil || !classical {
		t.Fatalf("prepare: %v %v", classical, err)
	}
	prepared, err := ReadKeysForMigration(path)
	if err != nil || len(prepared.Keys) != 6 {
		t.Fatalf("prepared %d keys: %v", len(prepared.Keys), err)
	}
	if _, err := ReadKeys(path); err == nil {
		t.Fatal("the server accepted a key file in migration")
	}
	fail := true
	adds, revoked := 0, map[string]bool{}
	transport := callFunc(func(_ context.Context, _, op string, b []byte) ([]byte, error) {
		switch op {
		case "get-application-keys":
			return lk.EncodeGetApplicationKeysResponse(response)
		case "start-key-challenge":
			challenge := []byte("test-challenge")
			return lk.EncodeStartApplicationKeyChallengeResponse(lk.StartApplicationKeyChallengeResponse{ChallengeId: "challenge", Challenge: &challenge, ExpiresAt: time.Now().Add(time.Minute).UTC().Truncate(time.Second)})
		case "add-key":
			req, err := lk.DecodeAddApplicationKeyRequest(b)
			if err != nil {
				return nil, err
			}
			addition, err := lk.DecodeApplicationKeyAddition(req.Request.Addition)
			if err != nil {
				return nil, err
			}
			if addition.Algorithm != rp.AlgorithmMlDsa65 {
				t.Error("added a key that is not ML-DSA")
			}
			if adds == 1 && fail {
				return nil, errors.New("network unavailable")
			}
			adds++
			attestation := lk.ApplicationKeyAttestation{SubjectDomain: addition.SubjectDomain, SubjectUserId: addition.SubjectUserId, ApplicationId: addition.ApplicationId, InstanceId: addition.InstanceId, KeyId: addition.KeyId, KeyUsage: addition.KeyUsage, Algorithm: addition.Algorithm, PublicKey: addition.PublicKey, Fingerprint: addition.Fingerprint, KeyExpiresAt: addition.ExpiresAt, AttestationExpiresAt: addition.ExpiresAt}
			encoded, err := lk.EncodeApplicationKeyAttestation(attestation)
			if err != nil {
				return nil, err
			}
			response.Keys = append(response.Keys, lk.SignedApplicationKeyAttestation{Attestation: encoded})
			return lk.EncodeAddApplicationKeyResponse(lk.AddApplicationKeyResponse{Attestation: lk.SignedApplicationKeyAttestation{Attestation: encoded}})
		case "revoke-key":
			req, err := lk.DecodeRevokeApplicationKeyRequest(b)
			if err != nil {
				return nil, err
			}
			revoked[req.Revocation.TargetKeyId] = true
			return lk.EncodeRevokeApplicationKeyResponse(lk.RevokeApplicationKeyResponse{})
		}
		return nil, errors.New("unexpected operation " + op)
	})
	if err := MigrateKeys(context.Background(), transport, path); err == nil {
		t.Fatal("a failed addition was reported as success")
	}
	if after, err := ReadKeysForMigration(path); err != nil || !reflect.DeepEqual(after, prepared) || len(revoked) != 0 {
		t.Fatalf("a failed migration changed the keys: %v", err)
	}
	fail = false
	if err := MigrateKeys(context.Background(), transport, path); err != nil {
		t.Fatal(err)
	}
	final, err := ReadKeys(path)
	if err != nil {
		t.Fatal(err)
	}
	if !reflect.DeepEqual(final.Keys, prepared.Keys[3:]) || adds != 3 || len(revoked) != 3 {
		t.Fatalf("adds=%d revoked=%v keys=%d", adds, revoked, len(final.Keys))
	}
	if info, err := os.Stat(path); err != nil || info.Mode().Perm() != 0600 {
		t.Fatalf("private keys are readable by others: %v", err)
	}
}
