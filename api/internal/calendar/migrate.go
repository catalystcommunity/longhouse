package calendar

import (
	"context"
	"encoding/base64"
	"os"
	"path/filepath"

	rp "github.com/catalystcommunity/linkkeys/sdks/regular-rp/go"
	lk "github.com/catalystcommunity/linkkeys/sdks/regular-rp/go/generated"
)

// PrepareMigration adds one ML-DSA-65 key to the file for each Ed25519 key. It
// makes no network call. Store the file durably before MigrateKeys, so that no
// enrolled key exists whose seed is lost. It reports whether the file still
// has Ed25519 keys. A repeated call keeps the keys that exist.
func PrepareMigration(path string) (bool, error) {
	keys, err := ReadKeysForMigration(path)
	if err != nil {
		return false, err
	}
	have := map[string]bool{}
	for _, key := range keys.Keys {
		have[key.KeyID] = true
	}
	classical, added := false, false
	for _, key := range keys.Keys {
		if key.Algorithm == algorithmMlDsa65 {
			continue
		}
		classical = true
		if id := replacementKeyID(key.KeyID); !have[id] {
			_, seed, _, err := rp.NewSigningKeyPair()
			if err != nil {
				return false, err
			}
			keys.Keys = append(keys.Keys, Key{KeyID: id, Algorithm: algorithmMlDsa65, Seed: base64.StdEncoding.EncodeToString(seed[:])})
			added = true
		}
	}
	if added {
		err = replaceKeysFile(path, keys)
	}
	return classical, err
}

func replacementKeyID(id string) string { return id + "-pq" }

// MigrateKeys enrolls the ML-DSA-65 keys with the quorum of the Ed25519 keys,
// revokes the Ed25519 keys, and leaves only the new keys in the file. It can
// stop at any step and continue on the next call. It needs no API key.
func MigrateKeys(ctx context.Context, transport lk.Transport, path string) error {
	if _, err := PrepareMigration(path); err != nil {
		return err
	}
	keys, err := ReadKeysForMigration(path)
	if err != nil {
		return err
	}
	held := make([]rp.HeldApplicationKey, 0, len(keys.Keys))
	for _, key := range keys.Keys {
		signer, pub, err := key.Signer()
		if err != nil {
			return err
		}
		held = append(held, rp.HeldApplicationKey{KeyID: key.KeyID, KeyUsage: lk.KeyUsageSign, Algorithm: signer.Algorithm, PublicKey: pub, Seed: [32]byte(signer.PrivateKeyBytes)})
	}
	_, err = rp.MigrateToPostQuantum(ctx, lk.NewApplicationKeysClient(transport), rp.PostQuantumMigration{
		Instance: rp.InstanceRef{SubjectDomain: keys.Application.SubjectDomain, SubjectUserID: keys.Application.SubjectUserId, ApplicationID: keys.Application.ApplicationId, InstanceID: keys.InstanceID},
		Keys:     held,
		NewKeyID: func(old rp.HeldApplicationKey) string { return replacementKeyID(old.KeyID) },
		Save: func(remaining []rp.HeldApplicationKey) error {
			next := Keys{Application: keys.Application, InstanceID: keys.InstanceID}
			for _, key := range remaining {
				algorithm := algorithmMlDsa65
				if key.IsClassical() {
					algorithm = algorithmEd25519
				}
				next.Keys = append(next.Keys, Key{KeyID: key.KeyID, Algorithm: algorithm, Seed: base64.StdEncoding.EncodeToString(key.Seed[:])})
			}
			return replaceKeysFile(path, next)
		},
	})
	return err
}

// replaceKeysFile replaces the file in one step, so a failure never leaves a
// partial key file.
func replaceKeysFile(path string, keys Keys) error {
	directory, err := os.MkdirTemp(filepath.Dir(path), ".longhouse-keys-")
	if err != nil {
		return err
	}
	defer os.RemoveAll(directory)
	next := filepath.Join(directory, "keys.json")
	if err := writeNewKeysFile(next, keys); err != nil {
		return err
	}
	return os.Rename(next, path)
}
