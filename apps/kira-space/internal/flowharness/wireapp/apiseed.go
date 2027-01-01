package wireapp

import (
	"context"
	"os"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
)

// APIVar is a seeded variable; a Secret keeps its Value in the secret store, never in the file.
type APIVar = testseam.SeedVariable

// The environment bindings of a collection that name no environment.
const (
	BindingOff    = "off"
	BindingActive = "active"
)

// WriteAPIFile writes a file into the api config folder and has it loaded, as an external edit
// would.
func (a *App) WriteAPIFile(t testing.TB, file string, text []byte) {
	t.Helper()
	a.writeConfig(t, "api", file, text)
}

// RemoveAPIFile deletes a file from the api config folder and reloads.
func (a *App) RemoveAPIFile(t testing.TB, file string) {
	t.Helper()
	a.removeConfig(t, "api", file)
}

// WriteEnvironmentFile writes a file into the environments folder and has it loaded.
func (a *App) WriteEnvironmentFile(t testing.TB, file string, text []byte) {
	t.Helper()
	a.writeConfig(t, "environments", file, text)
}

// RemoveEnvironmentFile deletes a file from the environments folder and reloads.
func (a *App) RemoveEnvironmentFile(t testing.TB, file string) {
	t.Helper()
	a.removeConfig(t, "environments", file)
}

func (a *App) writeConfig(t testing.TB, module, file string, text []byte) {
	t.Helper()
	dir := a.ConfigDir(module)
	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatal(err)
	}
	a.writeFile(filepath.Join(dir, file), text)
	a.syncConfig(t)
}

func (a *App) removeConfig(t testing.TB, module, file string) {
	t.Helper()
	if err := os.Remove(filepath.Join(a.ConfigDir(module), file)); err != nil {
		t.Fatal(err)
	}
	a.syncConfig(t)
}

func (a *App) syncConfig(t testing.TB) {
	t.Helper()
	if err := a.Test.SyncApiFiles(context.Background()); err != nil {
		t.Fatalf("sync api files: %v", err)
	}
}

// SeedCollection writes a collection file named after name, with vars, and returns its row. It
// reads the active environment, as a new collection does.
func (a *App) SeedCollection(t testing.TB, name string, vars ...APIVar) model.Collection {
	t.Helper()
	return a.SeedCollectionBound(t, name, BindingActive, vars...)
}

// SeedCollectionBound writes a collection file reading binding (off, active or an environment
// stem) and returns its row.
func (a *App) SeedCollectionBound(t testing.TB, name, binding string, vars ...APIVar) model.Collection {
	t.Helper()
	seeded, err := a.Test.SeedCollection(context.Background(), testseam.SeedCollectionArgs{Name: name, Binding: binding, Variables: vars})
	if err != nil {
		t.Fatalf("seed collection %s: %v", name, err)
	}
	tree, err := a.W.Collections.List()
	if err != nil {
		t.Fatal(err)
	}
	for _, c := range tree.Collections {
		if c.File == seeded.File {
			return c.Collection
		}
	}
	t.Fatalf("collection file %s did not load", seeded.File)
	return model.Collection{}
}

// BindCollection sets the collection's environment binding through the bridge, as the picker does.
func (a *App) BindCollection(t testing.TB, collectionID, binding string) {
	t.Helper()
	if err := a.W.Collections.SetEnvironment(bridge.CollectionsSetEnvironmentArgs{CollectionID: collectionID, Binding: binding}); err != nil {
		t.Fatal(err)
	}
}

// SeedEnvironment writes an environment file named after name, with vars, and returns its row.
func (a *App) SeedEnvironment(t testing.TB, name string, vars ...APIVar) model.Environment {
	t.Helper()
	seeded, err := a.Test.SeedEnvironment(context.Background(), testseam.SeedEnvironmentArgs{Name: name, Variables: vars})
	if err != nil {
		t.Fatalf("seed environment %s: %v", name, err)
	}
	envs, err := a.W.Environments.List()
	if err != nil {
		t.Fatal(err)
	}
	for _, e := range envs {
		if e.File == seeded.File {
			return e
		}
	}
	t.Fatalf("environment file %s did not load", seeded.File)
	return model.Environment{}
}
