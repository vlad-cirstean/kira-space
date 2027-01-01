// Package apifilestest seeds api and environment config files for tests: the tables project the
// files, so tests write a file and load it.
package apifilestest

import (
	"database/sql"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apifiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

// Var is a seeded variable; a Secret keeps its Value in the secret store, never in the file.
type Var struct {
	Name, Value string
	Secret      bool
}

// Fixture holds both file stores of the Api module and the secret namespace of each.
type Fixture struct {
	Store      *apifiles.Store
	Secrets    *environments.Secrets
	Env        *environments.Store
	EnvSecrets *environments.Secrets
}

// New builds the stores over temp folders; their cipher never starts, so tests load with Sync.
func New(t testing.TB, db *sql.DB, cipher *secrets.Cipher) *Fixture {
	t.Helper()
	store := secrets.NewStore(db, cipher)
	var d sqlb.Dialect
	sec := environments.NewSecrets(store, db, d, environments.CollectionSecretOwner)
	envSec := environments.NewSecrets(store, db, d, environments.SecretOwner)
	st, err := apifiles.New(apifiles.Options{DB: db, Dir: filepath.Join(t.TempDir(), "api"), Secrets: sec})
	if err != nil {
		t.Fatal(err)
	}
	env, err := environments.New(environments.Options{DB: db, Dir: filepath.Join(t.TempDir(), "environments"), Secrets: envSec})
	if err != nil {
		t.Fatal(err)
	}
	return &Fixture{Store: st, Secrets: sec, Env: env, EnvSecrets: envSec}
}

// Seeder writes files into the stores; Env may be nil when a test seeds no environment.
type Seeder struct {
	Store *apifiles.Store
	Env   *environments.Store
}

// WriteFile writes and loads a collection file in the api folder, as an external edit would.
func (s Seeder) WriteFile(t testing.TB, file string, text []byte) {
	t.Helper()
	if err := s.writeCollection(file, text); err != nil {
		t.Fatal(err)
	}
}

func (s Seeder) writeCollection(file string, text []byte) error {
	if err := fileservice.Host().WriteFile(filepath.Join(s.Store.Dir(), file), text, 0o644); err != nil {
		return err
	}
	s.Store.Sync()
	return nil
}

// WriteEnvironmentFile writes and loads a file in the environments folder.
func (s Seeder) WriteEnvironmentFile(t testing.TB, file string, text []byte) {
	t.Helper()
	if err := s.writeEnvironment(file, text); err != nil {
		t.Fatal(err)
	}
}

func (s Seeder) writeEnvironment(file string, text []byte) error {
	if err := fileservice.Host().WriteFile(filepath.Join(s.Env.Dir(), file), text, 0o644); err != nil {
		return err
	}
	s.Env.Sync()
	return nil
}

func (s Seeder) vars(stem string, vars []Var, put func(name, value string) error) ([]environments.Variable, error) {
	out := make([]environments.Variable, 0, len(vars))
	for _, v := range vars {
		if !v.Secret {
			out = append(out, environments.Variable{Name: v.Name, Value: v.Value})
			continue
		}
		ref := environments.SecretName(stem, v.Name)
		if err := put(ref, v.Value); err != nil {
			return nil, err
		}
		out = append(out, environments.Variable{Name: v.Name, Secret: "${secret:" + ref + "}"})
	}
	return out, nil
}

// Collection writes an empty collection file named after name, with vars, returning its file name.
// The collection reads the active environment, as a new collection does.
func (s Seeder) Collection(t testing.TB, name string, vars ...Var) string {
	t.Helper()
	return s.CollectionBound(t, name, environments.BindingActive, vars...)
}

// CollectionBound is Collection with an explicit environment binding.
func (s Seeder) CollectionBound(t testing.TB, name string, binding environments.Binding, vars ...Var) string {
	t.Helper()
	file, err := s.AddCollection(name, binding, vars...)
	if err != nil {
		t.Fatal(err)
	}
	return file
}

// AddCollection is CollectionBound for a caller with no test handle.
func (s Seeder) AddCollection(name string, binding environments.Binding, vars ...Var) (string, error) {
	stem := environments.Slug(name, "collection")
	variables, err := s.vars(stem, vars, s.Store.PutSecret)
	if err != nil {
		return "", err
	}
	text, err := configfs.RenderYAML(apifiles.CollectionFile{Name: name, Environment: string(binding), Variables: variables, Items: []apifiles.Item{}}, "")
	if err != nil {
		return "", err
	}
	file := stem + apifiles.CollectionExt
	return file, s.writeCollection(file, text)
}

// Environment writes an environment file named after name, with vars, returning its file name.
func (s Seeder) Environment(t testing.TB, name string, vars ...Var) string {
	t.Helper()
	file, err := s.AddEnvironment(name, vars...)
	if err != nil {
		t.Fatal(err)
	}
	return file
}

// AddEnvironment is Environment for a caller with no test handle.
func (s Seeder) AddEnvironment(name string, vars ...Var) (string, error) {
	stem := environments.Slug(name, "environment")
	variables, err := s.vars(stem, vars, s.Env.PutSecret)
	if err != nil {
		return "", err
	}
	text, err := configfs.RenderYAML(environments.File{Name: name, Variables: variables}, "")
	if err != nil {
		return "", err
	}
	file := stem + environments.FileExt
	return file, s.writeEnvironment(file, text)
}
