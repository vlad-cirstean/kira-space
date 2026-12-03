// Package tokenauth mints, hashes and verifies bearer tokens: random base64url on the wire, salted
// SHA-256 at rest, constant-time compare.
package tokenauth

import (
	"crypto/rand"
	"crypto/sha256"
	"crypto/subtle"
	"encoding/base64"
)

const (
	TokenBytes = 32
	SaltBytes  = 16
)

// A short read or crypto/rand error is a hard failure — never a weaker token.
func Mint() (plain string, hash, salt []byte, err error) {
	tok := make([]byte, TokenBytes)
	if _, err := rand.Read(tok); err != nil {
		return "", nil, nil, err
	}
	salt = make([]byte, SaltBytes)
	if _, err := rand.Read(salt); err != nil {
		return "", nil, nil, err
	}
	return base64.RawURLEncoding.EncodeToString(tok), Hash(tok, salt), salt, nil
}

func Hash(tok, salt []byte) []byte {
	sum := sha256.Sum256(append(append([]byte{}, salt...), tok...))
	return sum[:]
}

// An undecodable presented token fails like any other mismatch, after still doing the comparison so
// its cost doesn't itself leak information.
func Verify(presented string, hash, salt []byte) bool {
	tok, err := base64.RawURLEncoding.DecodeString(presented)
	if err != nil {
		tok = nil
	}
	return subtle.ConstantTimeCompare(Hash(tok, salt), hash) == 1
}
