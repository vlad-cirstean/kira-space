package areas_test

import (
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/oldhome"
	"github.com/kirathecat/kira-studio/apps/kira-space/tools/coremap/areas"
)

func TestOldHomesSplitTheSameTables(t *testing.T) {
	if !slices.Equal(oldhome.SplitTables, areas.SplitTables) {
		t.Errorf("oldhome splits %v, areas %v", oldhome.SplitTables, areas.SplitTables)
	}
}
