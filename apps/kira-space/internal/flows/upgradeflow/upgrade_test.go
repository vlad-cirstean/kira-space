package upgradeflow_test

import (
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/oldhome"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
)

func TestUpgradeKeepsEveryRow(t *testing.T) {
	for _, tag := range oldhome.Tags {
		t.Run(tag, func(t *testing.T) {
			app := wireapp.New(t)
			before, after := upgrade(t, app, tag)
			check(t, oldhome.Compare(before, after))

			app.Restart()
			app.Quit(t)
			check(t, oldhome.Again(after, read(t, app.SpaceHome)))
		})
	}
}
