package upgradeflow_test

import (
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/oldhome"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
)

// A machine's own Docker engine would have the backend write restore rows no upgrade made.
func TestMain(m *testing.M) {
	if err := os.Setenv("DOCKER_HOST", "unix:///nonexistent/docker.sock"); err != nil {
		panic(err)
	}
	os.Exit(rig.Main(m))
}

// staged unpacks the home of tag into d, beside an app's own, ready for app.CrashTo.
func staged(t *testing.T, d *rig.Dirs, tag string) *oldhome.Home {
	t.Helper()
	return oldhome.Unpack(t, tag, oldhome.Dirs{
		Root: d.Root, Space: filepath.Join(d.Root, "old-space"), User: d.Home, Work: d.Work,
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
	h := staged(t, app.Dirs, tag)
	before = read(t, h.Space)
	app.CrashTo(h.Snapshot)
	settled(t, app.SpaceHome)
	app.Quit(t)
	return before, read(t, app.SpaceHome)
}

// settled waits until the start's own jobs stopped writing: they run on after the app serves, and a
// quit would leave the rest to the next start.
func settled(t *testing.T, space string) {
	t.Helper()
	const quiet = time.Second
	last, since := read(t, space), time.Now()
	for deadline := since.Add(30 * time.Second); time.Since(since) < quiet; {
		if time.Now().After(deadline) {
			t.Fatal("the start did not settle")
		}
		time.Sleep(100 * time.Millisecond)
		now := read(t, space)
		if len(oldhome.Again(last, now).Differences) > 0 {
			since = time.Now()
		}
		last = now
	}
}

func check(t *testing.T, r oldhome.Report) {
	t.Helper()
	if len(r.Differences) > 0 {
		t.Errorf("%d differences:\n%s", len(r.Differences), r.Lines())
	}
}
