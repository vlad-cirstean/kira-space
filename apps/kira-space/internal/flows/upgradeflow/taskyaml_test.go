package upgradeflow_test

import (
	"context"
	"maps"
	"os"
	"path/filepath"
	"slices"
	"testing"

	"go.yaml.in/yaml/v3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/oldhome"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

const taskYAML = "task.yaml"

// copies lists the tasks that still have an index row, a write intent or a file of task.yaml.
func copies(t *testing.T, s *oldhome.State, space string) (rows, intents, files []string) {
	t.Helper()
	for table, out := range map[string]*[]string{"task_files": &rows, "task_file_intents": &intents} {
		for _, r := range s.Tables[table].Rows {
			if table == "task_file_intents" || r["rel_path"] == taskYAML {
				*out = append(*out, r["task_id"])
			}
		}
		slices.Sort(*out)
	}
	found, err := filepath.Glob(filepath.Join(space, "tasks", "*", taskYAML))
	if err != nil {
		t.Fatal(err)
	}
	for _, f := range found {
		files = append(files, filepath.Base(filepath.Dir(f)))
	}
	return rows, intents, files
}

// statedFields are the keys of a task's state.yaml, which an agent launch writes.
func statedFields(t *testing.T, app *wireapp.App, taskID, branchID string) []string {
	t.Helper()
	ctx := context.Background()
	if _, err := app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: branchID}); err != nil {
		t.Fatalf("StartAdHoc %s: %v", branchID, err)
	}
	raw, err := os.ReadFile(filepath.Join(app.SpaceHome, "tasks", taskID, "state.yaml"))
	if err != nil {
		t.Fatal(err)
	}
	var doc struct {
		Task map[string]any `yaml:"task"`
	}
	if err := yaml.Unmarshal(raw, &doc); err != nil {
		t.Fatal(err)
	}
	return slices.Sorted(maps.Keys(doc.Task))
}

func TestTaskYamlGone(t *testing.T) {
	t.Run("start", func(t *testing.T) {
		app := wireapp.New(t)
		h := staged(t, app.Dirs, "v0.3.40")
		before := read(t, h.Space)
		app.CrashTo(h.Snapshot)
		app.Quit(t)

		rows, intents, files := copies(t, read(t, app.SpaceHome), app.SpaceHome)
		if had, _, _ := copies(t, before, h.Space); len(had) == 0 || len(rows)+len(intents)+len(files) > 0 {
			t.Errorf("had %v; left rows %v, intents %v, files %v", had, rows, intents, files)
		}

		// The old task's state.yaml has the fields a task made today has.
		app.Restart()
		old := before.Tables["ade_task_branches"].Rows["branch-nobase"]
		made, err := app.W.AdeTask.CreateTask(context.Background(), adewire.CreateTaskArgs{Title: "Sample new task", CodeRepoIDs: []string{old["code_repo_id"]}})
		if err != nil {
			t.Fatal(err)
		}
		board, err := app.W.AdeTask.Board(context.Background())
		if err != nil {
			t.Fatal(err)
		}
		at := slices.IndexFunc(board.Branches, func(b adewire.Branch) bool { return b.TaskID == made.ID })
		if at < 0 {
			t.Fatalf("the new task has no branch: %+v", board.Branches)
		}
		branch, err := app.W.AdeTask.SetTaskBranch(context.Background(), adewire.SetTaskBranchArgs{BranchID: board.Branches[at].ID, Name: "sample/new"})
		if err != nil {
			t.Fatal(err)
		}
		today := statedFields(t, app, made.ID, branch.ID)
		// The home's branches were never made in the repository: give one a name that is new there.
		renamed, err := app.W.AdeTask.SetTaskBranch(context.Background(), adewire.SetTaskBranchArgs{BranchID: old["id"], Name: "sample/from-old"})
		if err != nil {
			t.Fatal(err)
		}
		upgraded := statedFields(t, app, old["task_id"], renamed.ID)
		for _, field := range today {
			if !slices.Contains(upgraded, field) {
				t.Errorf("state.yaml of the old task lacks task.%s: has %v", field, upgraded)
			}
		}
	})

	// A kill between the file's removal and the row's leaves the row and the write intent.
	t.Run("killed in between", func(t *testing.T) {
		app := wireapp.New(t)
		h := staged(t, app.Dirs, "v0.3.40")
		had, _, _ := copies(t, read(t, h.Space), h.Space)
		db, err := sqlitex.Open(filepath.Join(h.Space, "kira.db"))
		if err != nil {
			t.Fatal(err)
		}
		if err := os.Remove(filepath.Join(h.Space, "tasks", had[0], taskYAML)); err != nil {
			t.Fatal(err)
		}
		if _, err := db.Exec(`INSERT INTO task_file_intents (task_id, rel_path, sha256, writer, created_at) VALUES (?, ?, '', 'kira', 0)`, had[0], taskYAML); err != nil {
			t.Fatal(err)
		}
		if err := db.Close(); err != nil {
			t.Fatal(err)
		}
		app.CrashTo(rig.TakeSnapshot(t, h.Space))
		app.Quit(t)
		if rows, intents, files := copies(t, read(t, app.SpaceHome), app.SpaceHome); len(rows)+len(intents)+len(files) > 0 {
			t.Errorf("left rows %v, intents %v, files %v", rows, intents, files)
		}
	})

	// A task on a host that cannot start keeps its row for a later start; the rest go.
	t.Run("stopped host", func(t *testing.T) {
		app := wireapp.New(t)
		h := staged(t, app.Dirs, "v0.3.40")
		had, _, _ := copies(t, read(t, h.Space), h.Space)
		db, err := sqlitex.Open(filepath.Join(h.Space, "kira.db"))
		if err != nil {
			t.Fatal(err)
		}
		if _, err := db.Exec(`UPDATE ade_tasks SET host_id = 'host-sample' WHERE id = ?`, had[0]); err != nil {
			t.Fatal(err)
		}
		if err := db.Close(); err != nil {
			t.Fatal(err)
		}
		app.CrashTo(rig.TakeSnapshot(t, h.Space))
		app.Quit(t)
		rows, _, _ := copies(t, read(t, app.SpaceHome), app.SpaceHome)
		if !slices.Equal(rows, had[:1]) {
			t.Errorf("rows left %v, want the host task's %v", rows, had[:1])
		}
	})
}
