package block_test

import (
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
)

// The generator writes a constant per row, so a channel without one would not reach Rust.
func TestEveryBlockChannelHasOneRow(t *testing.T) {
	var rows []string
	for _, r := range bridge.BlockChannels {
		rows = append(rows, r.Name)
	}
	slices.Sort(rows)
	want := slices.Clone(out.Channels)
	slices.Sort(want)
	if !slices.Equal(rows, want) {
		t.Errorf("rows %v, channels %v", rows, want)
	}
}
