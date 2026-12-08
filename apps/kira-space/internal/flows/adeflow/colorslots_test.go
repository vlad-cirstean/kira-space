package adeflow_test

import (
	"strconv"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/palette"
)

// task colours have 10 slots: the first 10 live tasks take 0-9 without repeat, each new one the
// free slot farthest from the live colours, the 11th reuses one, a patch outside 0-9 is refused.
func TestTaskColorSlotsTen(t *testing.T) {
	app := flowharness.New(t)
	seen := map[int]bool{}
	var last adewire.Task
	for i := range 11 {
		tk, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Task " + strconv.Itoa(i)})
		if err != nil {
			t.Fatal(err)
		}
		if tk.Color < 0 || tk.Color > 9 {
			t.Fatalf("task %d colour = %d, want 0-9", i, tk.Color)
		}
		if i < 10 && seen[tk.Color] {
			t.Fatalf("task %d repeats colour %d before all 10 are used", i, tk.Color)
		}
		if i == 1 {
			for s := range palette.TaskSlots {
				if !seen[s] && s != tk.Color && palette.SlotDistance(0, s) > palette.SlotDistance(0, tk.Color) {
					t.Fatalf("2nd task colour %d, but slot %d is farther from the first", tk.Color, s)
				}
			}
		}
		seen[tk.Color] = true
		last = tk
	}
	bad := 10
	if _, err := app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: last.ID, Patch: adewire.TaskPatch{Color: &bad}}); err == nil {
		t.Fatal("patch to colour 10 succeeded, want an error")
	}
	if got := taskOf(t, board(t, app), last.ID).Color; got == bad {
		t.Fatalf("colour = %d after refused patch", got)
	}
}
