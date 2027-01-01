package upgradeflow_test

import (
	"bytes"
	"os"
	"path/filepath"
	"reflect"
	"strconv"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/oldhome"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

func TestUpgradeRefused(t *testing.T) {
	for _, version := range []int{999, 139} {
		t.Run(strconv.Itoa(version), func(t *testing.T) {
			var file string
			var before []byte
			var state *oldhome.State
			app, refusal := wireapp.NewRefused(t, wireapp.WithPreparedHome(func(d *rig.Dirs) {
				h := oldhome.Unpack(t, "v0.3.40", oldhome.Dirs{
					Root: d.Root, Space: filepath.Join(d.Root, "old-space"), User: d.Home, Work: d.Work,
				})
				db, err := sqlitex.Open(filepath.Join(h.Space, "kira.db"))
				if err != nil {
					t.Fatal(err)
				}
				if _, err := db.Exec(`UPDATE schema_version SET version = ?`, version); err != nil {
					t.Fatal(err)
				}
				if err := db.Close(); err != nil {
					t.Fatal(err)
				}
				rig.TakeSnapshot(t, h.Space).Restore(t, d.SpaceHome)
				state = read(t, d.SpaceHome)
				file = filepath.Join(d.SpaceHome, "kira.db")
				if before, err = os.ReadFile(file); err != nil {
					t.Fatal(err)
				}
			}))
			if refusal.Code == 0 {
				t.Error("the backend ended with code 0")
			}
			if !strings.Contains(refusal.Stderr, "schema_version ("+strconv.Itoa(version)+")") {
				t.Errorf("the message does not name the version: %s", refusal.Stderr)
			}
			after, err := os.ReadFile(file)
			if err != nil {
				t.Fatal(err)
			}
			if !bytes.Equal(uncounted(before), uncounted(after)) {
				t.Error("the database changed")
			}
			if !reflect.DeepEqual(state, read(t, app.SpaceHome)) {
				t.Error("the home changed")
			}
		})
	}
}

// uncounted zeroes the header's change counters (bytes 24 to 27 and 92 to 95), which opening the
// database bumps: sqlitex.Open's auto_vacuum pragma writes the first page.
func uncounted(db []byte) []byte {
	out := bytes.Clone(db)
	clear(out[24:28])
	clear(out[92:96])
	return out
}
