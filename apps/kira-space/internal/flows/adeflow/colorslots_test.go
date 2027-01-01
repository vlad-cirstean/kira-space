package adeflow_test

import (
	"strconv"
	"testing"

	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/internal/palette"
)

// task colours have 10 slots: the first 10 live tasks take 0-9 without repeat, each new one the
// free slot farthest from the live colours, the 11th reuses one, a patch outside 0-9 is refused.
func TestTaskColorSlotsTen(t *testing.T) {
	app := wireapp.New(t)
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

// Backend half of ade-v2-task-colours.spec.ts (contract ade-task-colours): live tasks never repeat
// a colour while a slot is free, restore included; with all 10 live, counts stay within 1 and
// archived history does not skew the pick.
func TestTaskColorNoRepeat(t *testing.T) {
	mask := flowtest.Mask("createdAt", "addedAt", "since", "startedAt", "finishedAt", "mergedAt", "exitCode")
	create := func(t *testing.T, app *wireapp.App, title string) adewire.Task {
		t.Helper()
		tk, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: title})
		if err != nil {
			t.Fatal(err)
		}
		return tk
	}

	t.Run("restore", func(t *testing.T) {
		app := wireapp.New(t)
		a := create(t, app, "A")
		if err := app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: a.ID}); err != nil {
			t.Fatal(err)
		}
		b := create(t, app, "B")
		if _, err := app.W.AdeTask.RestoreTask(ctx, adewire.TaskArgs{TaskID: a.ID}); err != nil {
			t.Fatal(err)
		}
		bd := board(t, app)
		if ca, cb := taskOf(t, bd, a.ID).Color, taskOf(t, bd, b.ID).Color; ca == cb {
			t.Fatalf("restored task and live task share colour %d with 8 slots free", ca)
		}
		app.Contract(t, "ade-task-colours", "AdeTaskService.Board#restore", bd, mask)
	})

	t.Run("spread", func(t *testing.T) {
		app := wireapp.New(t)
		create(t, app, "T0")
		for round := range 3 {
			var batch []adewire.Task
			for i := range 9 {
				batch = append(batch, create(t, app, "Old "+strconv.Itoa(round)+"-"+strconv.Itoa(i)))
			}
			for _, tk := range batch {
				if err := app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: tk.ID}); err != nil {
					t.Fatal(err)
				}
			}
		}
		for i := range 12 {
			create(t, app, "Live "+strconv.Itoa(i))
		}
		bd := board(t, app)
		counts := make([]int, palette.TaskSlots)
		for _, tk := range bd.Tasks {
			counts[tk.Color]++
		}
		lo, hi := counts[0], counts[0]
		for _, n := range counts {
			lo, hi = min(lo, n), max(hi, n)
		}
		if hi-lo > 1 {
			t.Fatalf("live tasks per slot = %v, want counts within 1", counts)
		}
		app.Contract(t, "ade-task-colours", "AdeTaskService.Board#spread", bd, mask)
	})
}
