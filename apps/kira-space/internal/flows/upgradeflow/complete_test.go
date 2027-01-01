package upgradeflow_test

import (
	"maps"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/oldhome"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
)

func TestHomesComplete(t *testing.T) {
	for _, tag := range oldhome.Tags {
		t.Run(tag, func(t *testing.T) {
			file, err := oldhome.File(tag)
			if err != nil {
				t.Fatal(err)
			}
			manifest, entries, err := oldhome.Load(file)
			if err != nil {
				t.Fatal(err)
			}
			for _, e := range entries {
				for _, found := range oldhome.Private(e.Name, e.Data, "") {
					t.Error(found)
				}
			}
			h := staged(t, rig.NewHome(t, rig.HomeOptions{}), tag)
			s := read(t, h.Space)
			if manifest.Tag != tag || !maps.Equal(s.Versions, manifest.Versions) {
				t.Errorf("manifest %s %v, home %v", manifest.Tag, manifest.Versions, s.Versions)
			}
			for name, table := range s.Tables {
				if len(table.Rows) == 0 {
					t.Errorf("table %s has no row", name)
				}
			}
			if left := oldhome.UnchangedSteps(s); len(left) > 0 {
				t.Errorf("no row for the steps %v", left)
			}
		})
	}
}
