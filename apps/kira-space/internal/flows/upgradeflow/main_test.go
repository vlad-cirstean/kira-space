package upgradeflow_test

import (
	"os"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/oldhome"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
)

func TestMain(m *testing.M) { os.Exit(rig.Main(m)) }

// staged unpacks the home of tag beside app's own, ready for app.CrashTo.
func staged(t *testing.T, app *wireapp.App, tag string) *oldhome.Home {
	t.Helper()
	return oldhome.Unpack(t, tag, oldhome.Dirs{
		Root: app.Root, Space: filepath.Join(app.Root, "old-space"), User: app.Home, Work: app.Work,
	})
}

func read(t *testing.T, space string) *oldhome.State {
	t.Helper()
	s, err := oldhome.Read(space)
	if err != nil {
		t.Fatal(err)
	}
	return s
}

// upgrade starts the backend on the home of tag and quits it, returning the state before and after.
func upgrade(t *testing.T, app *wireapp.App, tag string) (before, after *oldhome.State) {
	t.Helper()
	h := staged(t, app, tag)
	before = read(t, h.Space)
	app.CrashTo(h.Snapshot)
	app.Quit(t)
	return before, read(t, app.SpaceHome)
}

func check(t *testing.T, r oldhome.Report) {
	t.Helper()
	if len(r.Differences) > 0 {
		t.Errorf("%d differences:\n%s", len(r.Differences), r.Lines())
	}
}
