package upgradeflow_test

import (
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	bridge "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
)

// The restricted connections of the home that have a file.
var held = map[string]string{
	"Sample SQLite": "sample-sqlite.yaml", "Sample Postgres": "sample-postgres.yaml",
	"Sample MySQL": "sample-mysql.yaml", "Sample MongoDB": "sample-mongodb.yaml",
}

const brokenName = "Sample MySQL"

func connFile(space, name string) string {
	return filepath.Join(space, "config", "connections", held[name])
}

func readFile(t *testing.T, path string) string {
	t.Helper()
	b, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	return string(b)
}

func write(t *testing.T, path, content string) {
	t.Helper()
	if err := os.WriteFile(path, []byte(content), 0o600); err != nil {
		t.Fatal(err)
	}
}

func denies(file string) bool {
	return strings.Contains(file, "read: deny") && strings.Contains(file, "write: deny") && strings.Contains(file, "ddl: deny")
}

// prompts are the ids of the named connections the user still owes a look, by name.
func prompts(t *testing.T, app *wireapp.App) map[string]string {
	t.Helper()
	list, err := app.W.Connections.List()
	if err != nil {
		t.Fatal(err)
	}
	out := map[string]string{}
	for _, c := range list {
		if c.McpQueriesHeld && held[c.Name] != "" {
			if out[c.Name] != "" {
				t.Errorf("%s is listed twice", c.Name)
			}
			out[c.Name] = c.ID
		}
	}
	return out
}

func TestHeldConnections(t *testing.T) {
	// "start" holds the files as the old version left them; "killed" is a home whose database the
	// steps already changed, its files not yet written.
	for _, state := range []string{"start", "killed"} {
		t.Run(state, func(t *testing.T) {
			app := wireapp.New(t)
			h := staged(t, app.Dirs, "v0.3.40")
			broken := connFile(h.Space, brokenName)
			good := readFile(t, broken)
			write(t, broken, good+"\n: [\n")
			var snap *rig.Snapshot
			if state == "killed" {
				snap = stoppedAt(t, h.Space, 155)
			} else {
				snap = rig.TakeSnapshot(t, h.Space)
			}
			app.CrashTo(snap)

			for name := range held {
				file := readFile(t, connFile(app.SpaceHome, name))
				if denies(file) == (name == brokenName) {
					t.Errorf("%s, broken %v: the file denies %v", name, name == brokenName, denies(file))
				}
			}

			// The mended file is written at its next load.
			write(t, connFile(app.SpaceHome, brokenName), good)
			app.Restart()
			asked := prompts(t, app)
			if !denies(readFile(t, connFile(app.SpaceHome, brokenName))) {
				t.Errorf("%s: the mended file does not deny", brokenName)
			}
			var names []string
			for name := range asked {
				names = append(names, name)
			}
			slices.Sort(names)
			if len(names) != len(held) {
				t.Fatalf("prompts for %v, want one for each of %v", names, held)
			}
			for _, id := range asked {
				if err := app.W.Connections.DismissMcpNotice(bridge.ConnectionsIDArgs{ID: id}); err != nil {
					t.Fatal(err)
				}
			}
			app.Restart()
			if again := prompts(t, app); len(again) > 0 {
				t.Errorf("asked again: %v", again)
			}
		})
	}
}
