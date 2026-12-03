// Package mcpauth mints, persists and verifies the DB MCP bearer token: 32 random bytes, base64url
// on the wire, sha256(salt‖token) at rest.
package mcpauth

import (
	"context"
	"encoding/json"
	"fmt"
	"net/http"
	"os"
	"path/filepath"
	"time"

	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/tokenauth"
	"github.com/modelcontextprotocol/go-sdk/auth"
)

// TTL is every token's fixed lifetime, for both servers.
const TTL = 7 * 24 * time.Hour

// Record is the at-rest shape: hash and salt only; plaintext is never written as this record
// (HelperTokenPathNamed is a scoped exception).
type Record struct {
	Hash      []byte    `json:"hash"`
	Salt      []byte    `json:"salt"`
	ExpiresAt time.Time `json:"expiresAt,omitempty"`
}

// MintTTL returns a fresh plain token (shown once) and its Record, ExpiresAt = now+ttl; a
// crypto/rand failure is a hard error.
func MintTTL(ttl time.Duration) (plain string, rec Record, err error) {
	plain, hash, salt, err := tokenauth.Mint()
	if err != nil {
		return "", Record{}, fmt.Errorf("mcpauth: mint: %w", err)
	}
	return plain, Record{
		Hash:      hash,
		Salt:      salt,
		ExpiresAt: time.Now().Add(ttl),
	}, nil
}

// Verify compares sha256(salt‖presented) to rec.Hash in constant time; expiry is Check's job.
func Verify(presented string, rec Record) bool {
	return tokenauth.Verify(presented, rec.Hash, rec.Salt)
}

// Expired reports whether rec has lapsed; a zero ExpiresAt (pre-M1 file) never expires.
func Expired(rec Record, now time.Time) bool {
	return !rec.ExpiresAt.IsZero() && !now.Before(rec.ExpiresAt)
}

// Outcome distinguishes the three bearer-check results; a lapsed token must not read as a wrong
// one, since remedies differ.
type Outcome int

const (
	OutcomeValid Outcome = iota
	OutcomeExpired
	OutcomeInvalid
)

// Check compares hashes before expiry, so a wrong token never learns the real expiry.
func Check(presented string, rec Record, now time.Time) Outcome {
	if !Verify(presented, rec) {
		return OutcomeInvalid
	}
	if Expired(rec, now) {
		return OutcomeExpired
	}
	return OutcomeValid
}

// TokenVerifier is the server's auth.TokenVerifier; load reads the current record under lock so a
// Regenerate applies to the next request.
func TokenVerifier(label string, load func() Record) auth.TokenVerifier {
	return func(_ context.Context, token string, _ *http.Request) (*auth.TokenInfo, error) {
		rec := load()
		switch Check(token, rec, time.Now()) {
		case OutcomeValid:
			return &auth.TokenInfo{}, nil
		case OutcomeExpired:
			// the registered command never carries the token; the live plaintext sits only in the
			// helper mirror file, rewritten by Regenerate.
			return nil, fmt.Errorf("%w: the %s MCP token expired at %s. Press Regenerate in Kira Space's Studio MCP settings to mint a fresh one — no need to re-register this server.",
				auth.ErrInvalidToken, label, rec.ExpiresAt.Format(time.RFC3339))
		default:
			return nil, auth.ErrInvalidToken
		}
	}
}

// PathNamed returns name's token file under home.
func PathNamed(home, name string) string {
	return filepath.Join(home, name+"-token.json")
}

// HelperTokenPathNamed returns name's plaintext headersHelper mirror: a scoped exception to
// hash-only at rest. The helper script must read the live plaintext at connection time, even after
// a restart; the file is 0600 and read back only to verify against the Record. Exposure is this OS
// user, better than argv, readable by every local uid.
func HelperTokenPathNamed(home, name string) string {
	return filepath.Join(home, name+"-header.token")
}

// Load reads path's Record; a missing file is ok=false, not an error.
func Load(path string) (Record, bool, error) {
	data, err := fileservice.Host().ReadFile(path)
	if err != nil {
		if os.IsNotExist(err) {
			return Record{}, false, nil
		}
		return Record{}, false, fmt.Errorf("mcpauth: read %s: %w", path, err)
	}
	var rec Record
	if err := json.Unmarshal(data, &rec); err != nil {
		return Record{}, false, fmt.Errorf("mcpauth: parse %s: %w", path, err)
	}
	return rec, true, nil
}

// Save writes rec at 0600 via parent dir and temp-file rename: in-place truncation could leave a
// partial file that fails the next start.
func Save(path string, rec Record) error {
	data, err := json.Marshal(rec)
	if err != nil {
		return fmt.Errorf("mcpauth: encode %s: %w", path, err)
	}
	return writeFile(path, data, 0o600)
}

// SaveHelperToken persists plain at 0600, atomically like Save; call it on a fresh mint, never on a
// load-only path.
func SaveHelperToken(path, plain string) error {
	return writeFile(path, []byte(plain), 0o600)
}

// LoadHelperToken reads the plaintext back so the "show Command/Install" gate can confirm the
// mirror still verifies against the Record.
func LoadHelperToken(path string) (plain string, ok bool, err error) {
	data, err := fileservice.Host().ReadFile(path)
	if err != nil {
		if os.IsNotExist(err) {
			return "", false, nil
		}
		return "", false, fmt.Errorf("mcpauth: read %s: %w", path, err)
	}
	return string(data), true, nil
}

// writeFile writes atomically after creating the parent at 0700.
func writeFile(path string, data []byte, perm os.FileMode) error {
	dir := filepath.Dir(path)
	if err := fileservice.HostPrivate().MkdirAll(dir); err != nil {
		return fmt.Errorf("mcpauth: mkdir %s: %w", dir, err)
	}
	// WriteFile keeps an existing target's mode; static permissions re-tighten a looser file.
	if _, err := fileservice.HostPrivate().Write(path, data, fileservice.WriteOptions{Perm: perm, Static: true}); err != nil {
		return fmt.Errorf("mcpauth: write %s: %w", path, err)
	}
	return nil
}

// LoadOrMintTTL loads path's Record, or mints one if none exists or it lapsed; boot remints only
// when a human can read the plaintext.
func LoadOrMintTTL(path string, ttl time.Duration) (plain string, rec Record, minted bool, err error) {
	rec, ok, err := Load(path)
	if err != nil {
		return "", Record{}, false, err
	}
	if ok && rec.ExpiresAt.IsZero() {
		rec.ExpiresAt = time.Now().Add(ttl)
		if err := Save(path, rec); err != nil {
			return "", Record{}, false, err
		}
		return "", rec, false, nil
	}
	if ok && !Expired(rec, time.Now()) {
		return "", rec, false, nil
	}
	plain, rec, err = MintTTL(ttl)
	if err != nil {
		return "", Record{}, false, err
	}
	if err := Save(path, rec); err != nil {
		return "", Record{}, false, err
	}
	return plain, rec, true, nil
}
