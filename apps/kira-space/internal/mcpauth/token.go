// Package mcpauth mints, persists and verifies the DB MCP server's static bearer token: 32 crypto/rand
// bytes, base64url on the wire, sha256(salt‖token) at rest, one per server instance, in one small JSON file
// whose name the caller supplies, so the package stays storage-agnostic and importable from internal/dbmcp
// (verify) and internal/bridge (mint).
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

// TTL is every token's fixed lifetime, applied uniformly to both servers.
const TTL = 7 * 24 * time.Hour

// Record is the at-rest shape: hash+salt only, the plaintext is never written to disk as THIS
// record — HelperTokenPathNamed/SaveHelperToken below are a separate, deliberately scoped
// exception, a different file for a different purpose, never this one.
type Record struct {
	Hash      []byte    `json:"hash"`
	Salt      []byte    `json:"salt"`
	ExpiresAt time.Time `json:"expiresAt,omitempty"`
}

// MintTTL returns a fresh token in both forms needs: plain (rendered into the registration command
// exactly once) and the Record (what gets persisted), with ExpiresAt set to now+ttl. A short read
// or any crypto/rand error is a hard failure — never a weaker token.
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

// Verify recomputes sha256(salt‖presented) and compares against rec.Hash in constant time. Does
// not check expiry — Check wraps this plus the expiry test for the two-outcome distinction a
// lapsed-token response needs.
func Verify(presented string, rec Record) bool {
	return tokenauth.Verify(presented, rec.Hash, rec.Salt)
}

// Expired reports whether rec has lapsed as of now. A zero ExpiresAt (a pre-M1 file not yet
// stamped) never expires.
func Expired(rec Record, now time.Time) bool {
	return !rec.ExpiresAt.IsZero() && !now.Before(rec.ExpiresAt)
}

// Outcome distinguishes the three cases a bearer check can land in — a lapsed token must not be
// reported as a wrong one, since the remedies differ.
type Outcome int

const (
	OutcomeValid Outcome = iota
	OutcomeExpired
	OutcomeInvalid
)

// Check compares hashes first and only then tests expiry, so a wrong token never learns the real
// one's expiry instant.
func Check(presented string, rec Record, now time.Time) Outcome {
	if !Verify(presented, rec) {
		return OutcomeInvalid
	}
	if Expired(rec, now) {
		return OutcomeExpired
	}
	return OutcomeValid
}

// TokenVerifier is the auth.TokenVerifier the DB MCP server mounts. load reads the server's own
// current record under its own lock, so a Regenerate mid-flight is picked up by the very next
// request. label names the server in the lapsed-token error text ("kira-studio").
func TokenVerifier(label string, load func() Record) auth.TokenVerifier {
	return func(_ context.Context, token string, _ *http.Request) (*auth.TokenInfo, error) {
		rec := load()
		switch Check(token, rec, time.Now()) {
		case OutcomeValid:
			return &auth.TokenInfo{}, nil
		case OutcomeExpired:
			// F8: post-F2, the registered command never carries the token — the live plaintext
			// lives only in the helper token mirror file, which Regenerate rewrites in place.
			return nil, fmt.Errorf("%w: the %s MCP token expired at %s. Press Regenerate in Kira Space's Studio MCP settings to mint a fresh one — no need to re-register this server.",
				auth.ErrInvalidToken, label, rec.ExpiresAt.Format(time.RFC3339))
		default:
			return nil, auth.ErrInvalidToken
		}
	}
}

// PathNamed returns name's token file location under home — home is normally the app home.
func PathNamed(home, name string) string {
	return filepath.Join(home, name+"-token.json")
}

// HelperTokenPathNamed returns name's plaintext headersHelper mirror file under home: a scoped exception to
// the hash-only-at-rest rule. headersHelper (verified on CLI 2.1.280) lets `mcpinstall` register this
// server without the bearer token on a process argv, but the helper script must read the live plaintext at
// connection time, including after a restart mid-token-life. The file is 0600 (SaveHelperToken); the app
// reads it back (LoadHelperToken) only to confirm it verifies against the live Record. Exposure is this OS
// user, like internal/localsock's 0700 socket directory, and better than argv (readable by every local uid
// via /proc and EDR logs).
func HelperTokenPathNamed(home, name string) string {
	return filepath.Join(home, name+"-header.token")
}

// Load reads path's Record. A missing file returns ok=false with no error — there is nothing wrong
// with a server instance that has never been enabled or started before.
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

// Save writes rec to path, mode 0600, hash and salt only. It creates the parent directory (0700) first, or
// the first mint fails on a fresh machine. It writes a temp file and renames: truncating in place could
// leave a partial token file that Load fails to parse, taking the server down at next start. Rename is
// atomic (same filesystem), so a reader sees the old or new complete file.
func Save(path string, rec Record) error {
	data, err := json.Marshal(rec)
	if err != nil {
		return fmt.Errorf("mcpauth: encode %s: %w", path, err)
	}
	return writeFile(path, data, 0o600)
}

// SaveHelperToken persists plain to path (HelperTokenPathNamed), mode 0600, atomically like Save, so the
// headersHelper script never reads a truncated file. Call it whenever a fresh plaintext is minted
// (dbMcpTokenProviderFor's mint branch, Regenerate), never on a load-only path.
func SaveHelperToken(path, plain string) error {
	return writeFile(path, []byte(plain), 0o600)
}

// LoadHelperToken reads path's plaintext back: the embedded server's own "can I show
// Command/Install" gate needs to confirm the on-disk helper mirror still verifies against the
// currently-held Record, not just that this process minted a token at some point this run.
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

// writeFile writes atomically (fileservice) after ensuring the parent
// directory exists at mode 0700.
func writeFile(path string, data []byte, perm os.FileMode) error {
	dir := filepath.Dir(path)
	if err := fileservice.HostPrivate().MkdirAll(dir); err != nil {
		return fmt.Errorf("mcpauth: mkdir %s: %w", dir, err)
	}
	// WriteFile keeps an existing target's mode; static permissions re-tighten a file left looser.
	if _, err := fileservice.HostPrivate().Write(path, data, fileservice.WriteOptions{Perm: perm, Static: true}); err != nil {
		return fmt.Errorf("mcpauth: write %s: %w", path, err)
	}
	return nil
}

// LoadOrMintTTL loads path's Record, or mints and persists one with ttl if none exists or the stored one
// lapsed: the headless startup and embedded boot paths, neither an explicit "toggle on" event, so a token
// that may be authenticating a registered command is replaced only when it can no longer work (remint only
// when a human can read the new plaintext). minted reports a fresh mint (plain is "" otherwise: a hash
// cannot be reversed).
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
