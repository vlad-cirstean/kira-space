package environments

import (
	"context"
	"database/sql"
	"errors"
	"fmt"
	"sync"

	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

// SecretOwner owns every environment secret: one namespace of names a file's `${secret:name}`
// refers to. The collection files' secrets keep the owner "api".
const SecretOwner = "environments"

// ErrSecretUnreadable marks a saved value that cannot be decrypted.
var ErrSecretUnreadable = errors.New("environments: the saved secret cannot be read")

// Secrets is one namespace of sealed values: secret_values rows of scope variable and one owner.
type Secrets struct {
	store   *secrets.Store
	db      *sql.DB
	dialect sqlb.Dialect
	owner   string
}

// NewSecrets seals values under owner: SecretOwner for environments, "api" for collections.
func NewSecrets(store *secrets.Store, db *sql.DB, dialect sqlb.Dialect, owner string) *Secrets {
	return &Secrets{store: store, db: db, dialect: dialect, owner: owner}
}

// Status reports whether values can be sealed here.
func (s *Secrets) Status() secrets.Status { return s.store.Status() }

// Put seals value as name.
func (s *Secrets) Put(name, value string) error {
	return s.store.Put(s.db, secrets.ScopeVariable, s.owner, name, value)
}

// Delete removes name; an absent name is not an error.
func (s *Secrets) Delete(name string) error {
	c := kiraschema.SecretValues
	del := s.dialect.DeleteFrom(c.Table)
	del.Where(del.Equal(c.Scope, string(secrets.ScopeVariable)), del.Equal(c.Owner, s.owner), del.Equal(c.Name, name))
	_, err := sqlb.Exec(s.db, del)
	return err
}

// Names lists the saved names, never the values.
func (s *Secrets) Names() ([]string, error) {
	m, err := s.store.Names(secrets.ScopeVariable)
	if err != nil {
		return nil, err
	}
	return m[s.owner], nil
}

// Reveal opens one value; a name that is not set wraps configfs.ErrSecretMissing.
func (s *Secrets) Reveal(name string) (string, error) {
	return s.Snapshot().Secret(context.Background(), "", name)
}

// Opened is every secret of one namespace decrypted once: the values, and the names that cannot be
// read.
type Opened struct {
	vals       map[string]string
	unreadable map[string]error
}

// OpenAll decrypts every secret of the namespace once.
func (s *Secrets) OpenAll() (*Opened, error) {
	vals, unreadable, err := s.store.Open(secrets.ScopeVariable, s.owner)
	if err != nil {
		return nil, err
	}
	return &Opened{vals: vals, unreadable: unreadable}, nil
}

// Values lists every readable value, for masking.
func (o *Opened) Values() []string {
	out := make([]string, 0, len(o.vals))
	for _, v := range o.vals {
		out = append(out, v)
	}
	return out
}

// Source resolves ${secret:name} from the opened copy.
func (o *Opened) Source() configfs.SecretSource {
	return configfs.SecretSourceFunc(func(_ context.Context, _, name string) (string, error) {
		if bad, ok := o.unreadable[name]; ok {
			return "", fmt.Errorf("%w: %w", ErrSecretUnreadable, bad)
		}
		v, ok := o.vals[name]
		if !ok {
			return "", configfs.ErrSecretMissing
		}
		return v, nil
	})
}

// Snapshot resolves ${secret:name} for one send: the first reference decrypts every secret of the
// namespace once.
func (s *Secrets) Snapshot() configfs.SecretSource {
	var (
		once   sync.Once
		opened *Opened
		err    error
	)
	return configfs.SecretSourceFunc(func(ctx context.Context, ns, name string) (string, error) {
		once.Do(func() { opened, err = s.OpenAll() })
		if err != nil {
			return "", err
		}
		return opened.Source().Secret(ctx, ns, name)
	})
}
