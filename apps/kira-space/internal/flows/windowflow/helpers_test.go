package windowflow_test

import (
	"database/sql"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/appstorage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/hostcall"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	coreappstorage "github.com/kirathecat/kira-studio/internal/appstorage"
	"github.com/kirathecat/kira-studio/internal/sqlb"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// winGeom is a window to seed: its stored order and bounds, and seq, which orders the focus
// reports (a higher one is focused more recently).
type winGeom struct {
	key        string
	order      int
	x, y, w, h float64
	seq        int
}

func geom(key string, order int, x, y, w, h float64, seq int) winGeom {
	return winGeom{key, order, x, y, w, h, seq}
}

// setGeometry restarts the app with exactly these windows stored and open.
func setGeometry(t *testing.T, app *wireapp.App, geoms ...winGeom) {
	t.Helper()
	app.RestartAfter(func(db *sql.DB) {
		repo := &coreappstorage.WindowRepo{DB: db, Dialect: sqlb.Dialect{}}
		rows, err := repo.List()
		if err != nil {
			t.Fatal(err)
		}
		for _, r := range rows {
			if err := repo.Delete(r.Key); err != nil {
				t.Fatal(err)
			}
		}
		for _, g := range geoms {
			bounds := coreappstorage.WindowBounds{X: g.x, Y: g.y, Width: g.w, Height: g.h}
			if err := repo.Create(coreappstorage.WindowRecord{Key: g.key, Order: g.order, Bounds: &bounds}); err != nil {
				t.Fatal(err)
			}
		}
	})
	testx.WaitUntil(t, wait, func() bool {
		return !slices.ContainsFunc(geoms, func(g winGeom) bool { return !app.WindowMgr.Live(g.key) })
	})
	focus := slices.Clone(geoms)
	slices.SortStableFunc(focus, func(a, b winGeom) int { return a.seq - b.seq })
	for _, g := range focus {
		app.WindowMgr.Focus(t, g.key)
	}
}

// openFiles is the OS handing the app files to open.
func openFiles(t *testing.T, app *wireapp.App, paths ...string) {
	t.Helper()
	app.Os(t, hostcall.OsEvent{Event: hostcall.OsFilesOpened, Paths: paths})
}

// waitKeyed waits for the n-th window opened under a key of the app's own and returns all keys.
func waitKeyed(t *testing.T, app *wireapp.App, n int) []string {
	t.Helper()
	testx.WaitUntil(t, wait, func() bool { return len(app.WindowMgr.Log().OpenedKeyed) >= n })
	return app.WindowMgr.Log().OpenedKeyed
}

// openEphemeral opens a files window, which is never restored, over bounds and focuses it.
func openEphemeral(t *testing.T, app *wireapp.App, bounds appstorage.WindowBounds) string {
	t.Helper()
	loose := filepath.Join(app.Work, "ephemeral.json")
	if err := os.WriteFile(loose, []byte("{}\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	before := len(app.WindowMgr.Log().OpenedKeyed)
	openFiles(t, app, loose)
	keys := waitKeyed(t, app, before+1)
	key := keys[len(keys)-1]
	app.WindowMgr.Move(t, key, bounds)
	app.WindowMgr.Focus(t, key)
	return key
}

// skipped counts the app log lines saying an opened path was skipped.
func skipped(app *wireapp.App, path string) int {
	n := 0
	files, _ := filepath.Glob(filepath.Join(app.SpaceHome, "logs", "*.log"))
	for _, f := range files {
		raw, err := os.ReadFile(f)
		if err != nil {
			continue
		}
		for line := range strings.Lines(string(raw)) {
			if strings.Contains(line, "opened files: skip path") && strings.Contains(line, path) {
				n++
			}
		}
	}
	return n
}

// windowOf is the window owning terminal id's session.
func windowOf(t *testing.T, app *wireapp.App, id string) (string, bool) {
	t.Helper()
	res, err := app.W.Test.Terminal(ctx, testseam.TerminalArgs{TerminalID: id})
	if err != nil {
		t.Fatal(err)
	}
	return res.WindowKey, res.Found
}
