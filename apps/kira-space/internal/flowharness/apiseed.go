package flowharness

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apifiles/apifilestest"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// APIVar is a seeded variable; a Secret keeps its Value in the secret store, never in the file.
type APIVar = apifilestest.Var

func (a *App) seeder() apifilestest.Seeder {
	return apifilestest.Seeder{Store: a.W.ApiFiles, Env: a.W.EnvFiles}
}

// WriteAPIFile writes a file into the api config folder and loads it, as an external edit would.
func (a *App) WriteAPIFile(t testing.TB, file string, text []byte) {
	t.Helper()
	a.seeder().WriteFile(t, file, text)
}

// RemoveAPIFile deletes a file from the api config folder and reloads.
func (a *App) RemoveAPIFile(t testing.TB, file string) {
	t.Helper()
	if err := os.Remove(filepath.Join(a.W.ApiFiles.Dir(), file)); err != nil {
		t.Fatal(err)
	}
	a.W.ApiFiles.Sync()
}

// WriteEnvironmentFile writes a file into the environments folder and loads it.
func (a *App) WriteEnvironmentFile(t testing.TB, file string, text []byte) {
	t.Helper()
	a.seeder().WriteEnvironmentFile(t, file, text)
}

// RemoveEnvironmentFile deletes a file from the environments folder and reloads.
func (a *App) RemoveEnvironmentFile(t testing.TB, file string) {
	t.Helper()
	if err := os.Remove(filepath.Join(a.W.EnvFiles.Dir(), file)); err != nil {
		t.Fatal(err)
	}
	a.W.EnvFiles.Sync()
}

// SeedCollection writes a collection file named after name, with vars, and returns its row.
func (a *App) SeedCollection(t testing.TB, name string, vars ...APIVar) model.Collection {
	t.Helper()
	file := a.seeder().Collection(t, name, vars...)
	tree, err := a.W.Collections.List()
	if err != nil {
		t.Fatal(err)
	}
	for _, c := range tree.Collections {
		if c.File == file {
			return c.Collection
		}
	}
	t.Fatalf("collection file %s did not load", file)
	return model.Collection{}
}

// SeedCollectionBound writes a collection file reading binding (off, active or an environment
// stem) and returns its row.
func (a *App) SeedCollectionBound(t testing.TB, name string, binding environments.Binding, vars ...APIVar) model.Collection {
	t.Helper()
	file := a.seeder().CollectionBound(t, name, binding, vars...)
	tree, err := a.W.Collections.List()
	if err != nil {
		t.Fatal(err)
	}
	for _, c := range tree.Collections {
		if c.File == file {
			return c.Collection
		}
	}
	t.Fatalf("collection file %s did not load", file)
	return model.Collection{}
}

// BindCollection sets the collection's environment binding through the bridge, as the picker does.
func (a *App) BindCollection(t testing.TB, collectionID string, binding environments.Binding) {
	t.Helper()
	if err := a.W.Collections.SetEnvironment(bridge.CollectionsSetEnvironmentArgs{CollectionID: collectionID, Binding: string(binding)}); err != nil {
		t.Fatal(err)
	}
}

// SeedEnvironment writes an environment file named after name, with vars, and returns its row.
func (a *App) SeedEnvironment(t testing.TB, name string, vars ...APIVar) model.Environment {
	t.Helper()
	file := a.seeder().Environment(t, name, vars...)
	envs, err := a.W.Environments.List()
	if err != nil {
		t.Fatal(err)
	}
	for _, e := range envs {
		if e.File == file {
			return e
		}
	}
	t.Fatalf("environment file %s did not load", file)
	return model.Environment{}
}
