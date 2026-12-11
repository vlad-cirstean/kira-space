package repos

import (
	"testing"

	"github.com/kirathecat/kira-studio/internal/palette"
)

// slot indices in palette order: 0 red, 1 teal, 2 amber, 3 violet, 4 blue, 5 orange, 6 magenta,
// 7 green, 8 lime, 9 sky.
func TestPickColorSlotFarthest(t *testing.T) {
	farthest := func(used map[int]bool, free []int) int {
		best, bestGap := -1, -1.0
		for _, s := range free {
			gap := 99.0
			for u := range used {
				gap = min(gap, palette.SlotDistance(s, u))
			}
			if gap > bestGap {
				best, bestGap = s, gap
			}
		}
		return best
	}

	t.Run("empty board takes slot 0", func(t *testing.T) {
		if got := pickColorSlot(map[int]int{}); got != 0 {
			t.Fatalf("got %d, want 0", got)
		}
	})

	t.Run("free slot maximises the minimum distance to live colours", func(t *testing.T) {
		live := map[int]bool{0: true, 5: true}
		var free []int
		for s := range palette.TaskSlots {
			if !live[s] {
				free = append(free, s)
			}
		}
		got := pickColorSlot(map[int]int{0: 1, 5: 3})
		if live[got] || got != farthest(live, free) {
			t.Fatalf("got %d, want %d", got, farthest(live, free))
		}
	})

	t.Run("no free slot: least used, farthest from the rest", func(t *testing.T) {
		count := map[int]int{}
		for s := range palette.TaskSlots {
			count[s] = 2
		}
		count[3], count[7] = 1, 1
		want := 3
		if minGap(7, count) > minGap(3, count) {
			want = 7
		}
		if got := pickColorSlot(count); got != want {
			t.Fatalf("got %d, want %d", got, want)
		}
	})
}

func minGap(slot int, count map[int]int) float64 {
	gap := 99.0
	for o := range palette.TaskSlots {
		if o != slot && count[o] > 0 {
			gap = min(gap, palette.SlotDistance(slot, o))
		}
	}
	return gap
}
