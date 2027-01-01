package adeflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

// Backend half of editing in the task Files window; Contract ade-task-file-edit:
// tests/ui/ade-v2-task-file-edit.spec.ts asserts the same write.
const taskFileEditScenario = "ade-task-file-edit"

func TestTaskFileEdit(t *testing.T) {
	f, br := doneFixture(t, "feat/api-edit")
	app, wt := f.app, br.Worktree
	writeIn(t, wt, "notes.md", "# Notes\n")
	if err := os.Symlink(t.TempDir(), filepath.Join(wt, "escape")); err != nil {
		t.Fatal(err)
	}
	disk := func(root, rel string) string {
		b, err := os.ReadFile(filepath.Join(root, rel))
		if err != nil {
			t.Fatal(err)
		}
		return string(b)
	}
	read := func(app *wireapp.App, branchID, path string) string {
		c, err := app.W.AdeTask.TaskFileRead(ctx, bridge.AdeTaskFileArgs{BranchID: branchID, Path: path})
		if err != nil || c.Kind != "found" || c.Stat == nil {
			t.Fatalf("read %s = %+v, %v", path, c, err)
		}
		return c.Stat.Hash
	}
	write := func(branchID, path, text, base string) error {
		_, err := app.W.AdeTask.TaskFileWrite(ctx, bridge.AdeTaskFileWriteArgs{BranchID: branchID, Path: path, Text: text, BaseHash: base})
		return err
	}

	t.Run("save writes the worktree file", func(t *testing.T) {
		base := read(app, br.ID, "notes.md")
		args := bridge.AdeTaskFileWriteArgs{BranchID: br.ID, Path: "notes.md", Text: "# Notes\nedited\n", BaseHash: base}
		app.Contract(t, taskFileEditScenario, "args:AdeTaskService.TaskFileWrite", args, flowtest.Mask("branchId"))
		res, err := app.W.AdeTask.TaskFileWrite(ctx, args)
		if err != nil {
			t.Fatal(err)
		}
		if disk(wt, "notes.md") != args.Text {
			t.Fatalf("disk = %q", disk(wt, "notes.md"))
		}
		app.Contract(t, taskFileEditScenario, "AdeTaskService.TaskFileWrite", res)
	})

	t.Run("conflict leaves disk untouched", func(t *testing.T) {
		base := read(app, br.ID, "notes.md")
		writeIn(t, wt, "notes.md", "external\n")
		err := write(br.ID, "notes.md", "mine\n", base)
		if errCode(err) != "E_CONFLICT" || disk(wt, "notes.md") != "external\n" {
			t.Fatalf("err = %v, disk = %q", err, disk(wt, "notes.md"))
		}
		app.Contract(t, taskFileEditScenario, "AdeTaskService.TaskFileWrite#conflict", map[string]string{"code": errCode(err), "message": errMessage(err)})
	})

	t.Run("a .git pointer file is read only, the folder it stands for is not reachable", func(t *testing.T) {
		for _, p := range []string{".git", ".git/hooks/pre-commit"} {
			err := write(br.ID, p, "x", "")
			if errCode(err) != "E_BAD_REQUEST" || !strings.Contains(errMessage(err), "read only") {
				t.Fatalf("write %q = %v, want the read-only refusal", p, err)
			}
		}
		app.Contract(t, taskFileEditScenario, "AdeTaskService.TaskFileWrite#gitFile", map[string]string{"code": "E_BAD_REQUEST", "message": errMessage(write(br.ID, ".git", "x", ""))})
	})

	t.Run("escapes are refused", func(t *testing.T) {
		for _, bad := range []string{"../x", "escape/x.txt"} {
			if err := write(br.ID, bad, "x", ""); errCode(err) != "E_BAD_REQUEST" {
				t.Errorf("write %q = %v, want E_BAD_REQUEST", bad, err)
			}
		}
	})

	t.Run("a row without a worktree writes the main checkout", func(t *testing.T) {
		m := newTaskFixture(t, []fakeagent.Action{{Name: "done"}})
		mb := branchOf(t, board(t, m.app), m.taskID, m.repoID)
		commitIn(t, m.repo.Dir, "main.txt")
		base := read(m.app, mb.ID, "main.txt")
		if _, err := m.app.W.AdeTask.TaskFileWrite(ctx, bridge.AdeTaskFileWriteArgs{BranchID: mb.ID, Path: "main.txt", Text: "main edit\n", BaseHash: base}); err != nil {
			t.Fatal(err)
		}
		if disk(m.repo.Dir, "main.txt") != "main edit\n" {
			t.Fatalf("main checkout = %q", disk(m.repo.Dir, "main.txt"))
		}
		// .git edits like any file: no refusal, the bytes land on disk.
		hook := filepath.Join(".git", "hooks", "pre-commit")
		if err := os.MkdirAll(filepath.Join(m.repo.Dir, ".git", "hooks"), 0o755); err != nil {
			t.Fatal(err)
		}
		if _, err := m.app.W.AdeTask.TaskFileWrite(ctx, bridge.AdeTaskFileWriteArgs{BranchID: mb.ID, Path: hook, Text: "#!/bin/sh\n"}); err != nil {
			t.Fatalf("write %s = %v, want success", hook, err)
		}
		if disk(m.repo.Dir, hook) != "#!/bin/sh\n" {
			t.Fatalf("%s on disk = %q", hook, disk(m.repo.Dir, hook))
		}
	})

	t.Run("a host task is refused by name", func(t *testing.T) {
		h := newHostFixture(t, []fakeagent.Action{{Name: "done"}}, "")
		_, err := h.app.W.AdeTask.TaskFileWrite(ctx, bridge.AdeTaskFileWriteArgs{BranchID: h.branch(t).ID, Path: "a.txt", Text: "x"})
		wantErr(t, err, notOnHostText("Editing worktree files"))
	})
}
