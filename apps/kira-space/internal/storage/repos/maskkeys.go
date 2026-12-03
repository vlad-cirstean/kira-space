package repos

import (
	"crypto/rand"
	"database/sql"
	"fmt"

	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/sqlb"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// Cipher is internal/secrets' kira:v3: AES-256-GCM envelope; scope names the column kind, one per
// column.
type Cipher interface {
	Encrypt(scope secrets.Scope, plain string) (string, error)
	Decrypt(scope secrets.Scope, stored string) (string, error)
}

// maskKeyBytes is the correlation key's own size (plan: "32 random bytes, per connection").
const maskKeyBytes = 32

// MaskKeysRepo is the only reader and writer of connections.mask_correlation_key, so a key never
// reaches the renderer.
type MaskKeysRepo struct {
	db      *sql.DB
	cipher  Cipher
	Dialect sqlb.Dialect
}

// NewMaskKeys is separate from repos.New: it needs a Cipher that does not exist inside that
// constructor's aggregate.
func NewMaskKeys(db *sql.DB, cipher Cipher) *MaskKeysRepo {
	return &MaskKeysRepo{db: db, cipher: cipher}
}

// Get returns the connection's key, or nil if unminted; only EnsureKey writes.
func (r *MaskKeysRepo) Get(connectionID string) ([]byte, error) {
	c := kiraschema.Connections
	sb := r.Dialect.Select(c.MaskCorrelationKey).From(c.Table)
	sb.Where(sb.Equal(c.ID, connectionID))
	query, args := sb.Build()
	stored, err := sqlitex.QueryOne(r.db, func(row *sql.Row) (*string, error) {
		var s string
		if err := row.Scan(&s); err != nil {
			return nil, err
		}
		return &s, nil
	}, query, args...)
	if err != nil {
		return nil, fmt.Errorf("repos/maskkeys: get %s: %w", connectionID, err)
	}
	if stored == nil || *stored == "" {
		return nil, nil
	}
	plain, err := r.cipher.Decrypt(secrets.ScopeMaskKey, *stored)
	if err != nil {
		return nil, fmt.Errorf("repos/maskkeys: decrypt %s: %w", connectionID, err)
	}
	return []byte(plain), nil
}

// A connection with no correlating rule never gets one.
func (r *MaskKeysRepo) EnsureKey(connectionID string) ([]byte, error) {
	existing, err := r.Get(connectionID)
	if err != nil {
		return nil, err
	}
	if existing != nil {
		return existing, nil
	}
	key := make([]byte, maskKeyBytes)
	if _, err := rand.Read(key); err != nil {
		return nil, fmt.Errorf("repos/maskkeys: generate key: %w", err)
	}
	encrypted, err := r.cipher.Encrypt(secrets.ScopeMaskKey, string(key))
	if err != nil {
		return nil, fmt.Errorf("repos/maskkeys: encrypt %s: %w", connectionID, err)
	}
	c := kiraschema.Connections
	ub := r.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.MaskCorrelationKey, encrypted)).Where(ub.Equal(c.ID, connectionID), ub.Equal(c.MaskCorrelationKey, ""))
	res, err := sqlb.Exec(r.db, ub)
	if err != nil {
		return nil, fmt.Errorf("repos/maskkeys: set %s: %w", connectionID, err)
	}
	n, err := res.RowsAffected()
	if err != nil {
		return nil, fmt.Errorf("repos/maskkeys: set %s: %w", connectionID, err)
	}
	if n == 0 {
		// Lost the race or no row: this call's key was never persisted, so never hand it out.
		return r.Get(connectionID)
	}
	return key, nil
}

// Regenerate mints a new key unconditionally, only via the Privacy-tab action; every masked
// correlation tag changes.
func (r *MaskKeysRepo) Regenerate(connectionID string) error {
	key := make([]byte, maskKeyBytes)
	if _, err := rand.Read(key); err != nil {
		return fmt.Errorf("repos/maskkeys: generate key: %w", err)
	}
	return r.setKey(connectionID, key)
}

func (r *MaskKeysRepo) setKey(connectionID string, key []byte) error {
	encrypted, err := r.cipher.Encrypt(secrets.ScopeMaskKey, string(key))
	if err != nil {
		return fmt.Errorf("repos/maskkeys: encrypt %s: %w", connectionID, err)
	}
	c := kiraschema.Connections
	ub := r.Dialect.Update(c.Table)
	ub.Set(ub.Assign(c.MaskCorrelationKey, encrypted)).Where(ub.Equal(c.ID, connectionID))
	res, err := sqlb.Exec(r.db, ub)
	if err != nil {
		return fmt.Errorf("repos/maskkeys: set %s: %w", connectionID, err)
	}
	n, err := res.RowsAffected()
	if err != nil {
		return fmt.Errorf("repos/maskkeys: set %s: %w", connectionID, err)
	}
	if n == 0 {
		return fmt.Errorf("repos/maskkeys: set %s: no such connection", connectionID)
	}
	return nil
}
