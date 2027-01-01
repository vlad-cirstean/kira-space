package adeflow_test

import (
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
)

const filesWindowPrefix = "adefiles-"

// filesKeys lists the Files windows the fake window manager opened.
func filesKeys(app *wireapp.App) []string {
	var keys []string
	for _, r := range app.WindowMgr.Log().Opened {
		if strings.HasPrefix(r.Key, filesWindowPrefix) {
			keys = append(keys, r.Key)
		}
	}
	return keys
}

// Backend half of the task Files window, one per branch row; contract ade-task-files:
// tests/ui/ade-v2-task-files-window.spec.ts mocks the open args and window target and asserts the
// same result.
func TestTaskFilesWindow(t *testing.T) {
	f, brA := doneFixture(t, "feat/api-files-a")
	app, svc := f.app, f.app.W.AdeTask
	f.run(t, "feat/api-files-b")
	var brB adewire.Branch
	for _, r := range branchesOf(t, app, f.taskID) {
		if r.ID != brA.ID {
			brB = r
		}
	}
	if brB.ID == "" {
		t.Fatal("no second branch row")
	}
	opened := func() []string { return filesKeys(app) }
	target := func(key string) *adewire.TaskFilesWindowTarget {
		t.Helper()
		got, err := svc.FilesWindowTarget(ctx, adewire.WindowKeyArgs{WindowKey: key})
		if err != nil {
			t.Fatal(err)
		}
		return got
	}
	argsA := adewire.FilesWindowArgs{BranchID: brA.ID}

	app.Contract(t, taskFilesScenario, "args:AdeTaskService.OpenFilesWindow", argsA)
	if ok, err := svc.OpenFilesWindow(ctx, argsA); err != nil || !ok {
		t.Fatalf("first open = %v, %v, want true", ok, err)
	}
	keys := opened()
	if len(keys) != 1 {
		t.Fatalf("opened files windows = %v, want one", keys)
	}
	keyA := keys[0]
	if title := app.WindowMgr.Log().Titles[keyA]; !strings.HasPrefix(title, "Files · ") || !strings.HasSuffix(title, " · feat/api-files-a") {
		t.Fatalf("title = %q, want Files · task · branch", title)
	}
	if ok, err := svc.OpenFilesWindow(ctx, argsA); err != nil || ok {
		t.Fatalf("second open = %v, %v, want false (focus)", ok, err)
	}
	if got := app.WindowMgr.Log().Focused; len(got) == 0 || got[len(got)-1] != keyA || len(opened()) != 1 {
		t.Fatalf("focused = %v, opened = %v, want a focus on %s and no second window", got, opened(), keyA)
	}
	got := target(keyA)
	if got == nil || got.TaskID != f.taskID || got.BranchID != brA.ID || got.Open != nil {
		t.Fatalf("target = %+v, want task %s branch %s", got, f.taskID, brA.ID)
	}
	app.Contract(t, taskFilesScenario, "window", got)

	// Another row is another window.
	if ok, err := svc.OpenFilesWindow(ctx, adewire.FilesWindowArgs{BranchID: brB.ID}); err != nil || !ok {
		t.Fatalf("open B = %v, %v, want true", ok, err)
	}
	keys = opened()
	if len(keys) != 2 {
		t.Fatalf("opened = %v, want one window per row", keys)
	}
	keyB := keys[1]
	if gotB := target(keyB); gotB == nil || gotB.BranchID != brB.ID {
		t.Fatalf("target B = %+v, want branch %s", gotB, brB.ID)
	}

	// A path for an open window is pushed to that window only.
	mark := app.Events.Mark()
	withPath := adewire.FilesWindowArgs{BranchID: brA.ID, Path: "base.txt", Line: 3}
	app.Contract(t, taskFilesScenario, "args:AdeTaskService.OpenFilesWindow#path", withPath)
	if ok, err := svc.OpenFilesWindow(ctx, withPath); err != nil || ok {
		t.Fatalf("open A with a path = %v, %v, want false (focus)", ok, err)
	}
	evs := app.Events.Since(mark, adewire.ChannelFilesOpen)
	if len(evs) != 1 || evs[0].Window != keyA {
		t.Fatalf("filesOpen events = %+v, want one to %s", evs, keyA)
	}
	var open adewire.FileOpen
	evs[0].Decode(t, &open)
	if open.Path != "base.txt" || open.Line != 3 {
		t.Fatalf("open event = %+v", open)
	}
	app.Contract(t, taskFilesScenario, "openEvent", open)
	// The push is a doorbell: the window drains the path from its target, once.
	if drained := target(keyA); drained == nil || drained.Open == nil || drained.Open.Path != "base.txt" || drained.Open.Line != 3 {
		t.Fatalf("target after the push = %+v, want the pushed open", drained)
	}
	if again := target(keyA); again == nil || again.Open != nil {
		t.Fatalf("pushed open served twice: %+v", again)
	}

	// A path for a fresh window rides the target once.
	if _, err := svc.OpenFilesWindow(ctx, adewire.FilesWindowArgs{BranchID: brB.ID, Path: "base.txt"}); err != nil {
		t.Fatal(err)
	}
	// A window not yet listening drains the newest path from its target, once.
	if again := target(keyB); again == nil || again.Open == nil || again.Open.Path != "base.txt" {
		t.Fatalf("open on an existing window not kept for the target: %+v", again)
	}
	if again := target(keyB); again == nil || again.Open != nil {
		t.Fatalf("pending open served twice: %+v", again)
	}
	if _, err := svc.OpenFilesWindow(ctx, adewire.FilesWindowArgs{BranchID: brA.ID, Line: 2}); err == nil {
		t.Fatal("a line without a path was accepted")
	}

	// A native close releases that row's file session and forgets its key; the other row stays.
	for _, br := range []adewire.Branch{brA, brB} {
		if _, err := svc.TaskFiles(ctx, bridge.AdeTaskFilesDirArgs{BranchID: br.ID}); err != nil {
			t.Fatal(err)
		}
	}
	app.WindowMgr.Close(t, keyA)
	if holdsFileSession(t, app, brA.ID) || target(keyA) != nil {
		t.Fatal("window close left a file session or a target")
	}
	if !holdsFileSession(t, app, brB.ID) || target(keyB) == nil {
		t.Fatal("closing A released B")
	}
	if ok, err := svc.OpenFilesWindow(ctx, adewire.FilesWindowArgs{BranchID: brA.ID, Path: "base.txt", Line: 5}); err != nil || !ok {
		t.Fatalf("reopen = %v, %v, want true", ok, err)
	}
	keys = opened()
	if len(keys) != 3 || keys[2] == keyA {
		t.Fatalf("opened = %v, want a new key after a close", keys)
	}
	keyA = keys[2]
	if re := target(keyA); re == nil || re.Open == nil || re.Open.Path != "base.txt" || re.Open.Line != 5 {
		t.Fatalf("fresh window target = %+v, want the pending open", re)
	}
	if re := target(keyA); re == nil || re.Open != nil {
		t.Fatalf("pending open served twice: %+v", re)
	}

	// Removing the row closes its window.
	if err := svc.RemoveTaskBranch(ctx, adewire.RemoveTaskRowArgs{BranchID: brB.ID}); err != nil {
		t.Fatal(err)
	}
	if !slices.Contains(app.WindowMgr.Log().Closed, keyB) || target(keyB) != nil {
		t.Fatalf("removed row left its files window: closed = %v", app.WindowMgr.Log().Closed)
	}

	if err := svc.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: f.taskID}); err != nil {
		t.Fatal(err)
	}
	if !slices.Contains(app.WindowMgr.Log().Closed, keyA) || target(keyA) != nil {
		t.Fatalf("archive left a files window: closed = %v", app.WindowMgr.Log().Closed)
	}
	if _, err := svc.OpenFilesWindow(ctx, argsA); err == nil {
		t.Fatal("open on an archived task succeeded")
	}
}

// Backend half of review go-to-file: a path resolves against the branch's worktree, not the main
// checkout; contract ade-review-open: tests/ui/ade-v2-review-open.spec.ts.
func TestTaskFileGoToTarget(t *testing.T) {
	f, br := doneFixture(t, "feat/api-goto")
	app, svc := f.app, f.app.W.AdeTask
	if err := os.WriteFile(filepath.Join(br.Worktree, "base.txt"), []byte("base\nworktree\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(f.repo.Dir, "base.txt"), []byte("main checkout\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	args := adewire.TaskFileGoToTargetArgs{BranchID: br.ID, Rev: "main", Path: "base.txt"}
	app.Contract(t, "ade-review-open", "args:AdeTaskService.TaskFileGoToTarget", args)
	got, err := svc.TaskFileGoToTarget(ctx, args)
	if err != nil {
		t.Fatal(err)
	}
	if got.Kind != "live" || got.AbsPath != filepath.Join(br.Worktree, "base.txt") {
		t.Fatalf("go to target = %+v, want live in the branch worktree %s", got, br.Worktree)
	}
	if len(got.Hunks) != 1 || strings.Contains(fmt.Sprint(got.Hunks), "main checkout") || !strings.Contains(fmt.Sprint(got.Hunks), "worktree") {
		t.Fatalf("hunks = %+v, want the worktree's change, not the main checkout's", got.Hunks)
	}
	app.Contract(t, "ade-review-open", "goToTarget", got, flowtest.Mask("absPath"))

	gitOut(t, br.Worktree, "rm", "-q", "-f", "base.txt")
	hist, err := svc.TaskFileGoToTarget(ctx, args)
	if err != nil || hist.Kind != "historical" || hist.Path != "base.txt" {
		t.Fatalf("path gone from the worktree = %+v, %v, want historical", hist, err)
	}
	missing, err := svc.TaskFileGoToTarget(ctx, adewire.TaskFileGoToTargetArgs{BranchID: br.ID, Rev: "main", Path: "nope.txt"})
	if err != nil || missing.Kind != "unavailable" {
		t.Fatalf("missing path = %+v, %v, want unavailable", missing, err)
	}
	outside := filepath.Join(t.TempDir(), "outside.txt")
	if err := os.WriteFile(outside, []byte("x\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink(outside, filepath.Join(br.Worktree, "link.txt")); err != nil {
		t.Fatal(err)
	}
	for _, p := range []string{"../escape", "link.txt"} {
		_, err := svc.TaskFileGoToTarget(ctx, adewire.TaskFileGoToTargetArgs{BranchID: br.ID, Rev: "main", Path: p})
		if errCode(err) != "E_BAD_REQUEST" {
			t.Fatalf("path %q = %v, want E_BAD_REQUEST", p, err)
		}
	}
}
