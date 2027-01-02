package upgradeflow_test

import (
	"github.com/kirathecat/kira-studio/internal/testx"
	"io/fs"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/oldhome"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// kiraSteps are kira.db's .sql steps, in file order, as the product's store holds them.
func kiraSteps(t *testing.T) []sqlitex.Migration {
	t.Helper()
	files := os.DirFS(filepath.Join(testx.RepoRoot(t), "apps/kira-space-gpui/crates/kira-svc-store/migrations/kira"))
	names, err := fs.Glob(files, "*.sql")
	if err != nil || len(names) == 0 {
		t.Fatalf("no .sql steps: %v", err)
	}
	sources := make([]sqlitex.MigrationSource, 0, len(names))
	for _, file := range names {
		number, name, _ := strings.Cut(strings.TrimSuffix(file, ".sql"), "_")
		version, err := strconv.Atoi(number)
		if err != nil {
			t.Fatalf("%s: %v", file, err)
		}
		sources = append(sources, sqlitex.MigrationSource{Version: version, Name: name, File: file})
	}
	steps, err := sqlitex.LoadMigrations(files, sources)
	if err != nil {
		t.Fatal(err)
	}
	return steps
}

// stoppedAt runs the .sql steps up to version on the home, and returns it as a kill right after
// leaves it, the steps still in the WAL.
func stoppedAt(t *testing.T, space string, version int) *rig.Snapshot {
	t.Helper()
	steps := kiraSteps(t)
	db, err := sqlitex.Open(filepath.Join(space, "kira.db"))
	if err != nil {
		t.Fatal(err)
	}
	defer func() { _ = db.Close() }()
	if err := sqlitex.Migrate(db, slices.DeleteFunc(steps, func(m sqlitex.Migration) bool { return m.Version > version })); err != nil {
		t.Fatal(err)
	}
	snap := rig.TakeSnapshot(t, space)
	if !snap.Has("kira.db-wal") {
		t.Fatal("the steps left no WAL")
	}
	return snap
}

func TestUpgradeFromEachStep(t *testing.T) {
	for version := 141; version <= 155; version++ {
		t.Run(strconv.Itoa(version), func(t *testing.T) {
			app := wireapp.New(t)
			h := staged(t, app.Dirs, "v0.3.40")
			before := read(t, h.Space)
			app.CrashTo(stoppedAt(t, h.Space, version))
			settled(t, app.SpaceHome)
			app.Quit(t)
			check(t, oldhome.Compare(before, read(t, app.SpaceHome)))
		})
	}
}

const kills = 20

func TestUpgradeKilled(t *testing.T) {
	for _, tag := range []string{"v0.3.40", "v0.4.6"} {
		t.Run(tag, func(t *testing.T) {
			app := wireapp.New(t)
			h := staged(t, app.Dirs, tag)
			before := read(t, h.Space)
			app.Quit(t)

			h.Snapshot.Restore(t, app.SpaceHome)
			began := time.Now()
			app.Restart()
			took := time.Since(began)
			app.Quit(t)
			last := read(t, app.SpaceHome).Versions["kira.db"]
			if newest := oldhome.Latest()["kira.db"]; last != newest {
				t.Fatalf("the upgrade stopped at %d, want %d", last, newest)
			}

			early := 0
			for i := 1; i <= kills; i++ {
				after := took * time.Duration(i) / (kills + 1)
				h.Snapshot.Restore(t, app.SpaceHome)
				app.StartKilled(after)
				left := read(t, app.SpaceHome).Versions["kira.db"]
				if left < last {
					early++
				}
				app.Restart()
				settled(t, app.SpaceHome)
				app.Quit(t)
				report := oldhome.Compare(before, read(t, app.SpaceHome))
				t.Logf("kill after %v of %v: version %d", after.Round(time.Millisecond), took.Round(time.Millisecond), left)
				check(t, report)
				if t.Failed() {
					return
				}
			}
			if early == 0 {
				t.Errorf("no kill of %d fell before step %d", kills, last)
			}
		})
	}
}
