package adeflow_test

import (
	"database/sql"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/hostcall"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
)

// openedWindow is the key of the one window open() adds.
func openedWindow(t *testing.T, app *wireapp.App, open func()) string {
	t.Helper()
	before := app.WindowMgr.Keys()
	open()
	var added []string
	for _, key := range app.WindowMgr.Keys() {
		if !slices.Contains(before, key) {
			added = append(added, key)
		}
	}
	if len(added) != 1 {
		t.Fatalf("opened windows = %v, want one", added)
	}
	return added[0]
}

// storedWindows are the keys of the window rows.
func storedWindows(t *testing.T, app *wireapp.App) []string {
	t.Helper()
	var keys []string
	app.ReadDB(func(db *sql.DB) {
		rows, err := db.Query(`SELECT key FROM windows`)
		if err != nil {
			t.Fatal(err)
		}
		defer rows.Close()
		for rows.Next() {
			var key string
			if err := rows.Scan(&key); err != nil {
				t.Fatal(err)
			}
			keys = append(keys, key)
		}
		if err := rows.Err(); err != nil {
			t.Fatal(err)
		}
	})
	return keys
}

// openProofWindow saves a one-step proof on the task and opens its window.
func openProofWindow(t *testing.T, app *wireapp.App, taskID string) {
	t.Helper()
	folder, err := app.W.AdeTask.DetailsFolder(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatal(err)
	}
	dir := filepath.Join(folder.Path, "proofs", "window")
	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatal(err)
	}
	body := "---\nname: Window\nsteps:\n  - id: s1\n    description: x\n    view: markdown\n    inline: ok\n---\n"
	if err := os.WriteFile(filepath.Join(dir, "proof.md"), []byte(body), 0o644); err != nil {
		t.Fatal(err)
	}
	res, err := app.Test.SyncTaskFiles(ctx, testseam.SyncTaskFilesArgs{TaskID: taskID, SessionID: "session-1", Paths: []string{"proofs/window/proof.md"}})
	if err != nil || !strings.Contains(res.Reply, "accepted") {
		t.Fatalf("proof submit = %q, %v, want accepted", res.Reply, err)
	}
	if _, err := app.W.Proof.OpenWindow(bridge.ProofOpenArgs{TaskID: taskID, Slug: "window"}); err != nil {
		t.Fatal(err)
	}
}

// A backend that replaces a crashed one keeps the rows of windows never restored after a quit.
func TestFirstWindowsAfterRestart(t *testing.T) {
	f, br := doneFixture(t, "feat/api-restart")
	app := f.app
	reviewKey := openedWindow(t, app, func() { openReviewTarget(t, app, br.ID) })
	filesKey := openedWindow(t, app, func() {
		if _, err := app.W.AdeTask.OpenFilesWindow(ctx, adewire.FilesWindowArgs{BranchID: br.ID}); err != nil {
			t.Fatal(err)
		}
	})
	loose := filepath.Join(app.Root, "loose.go")
	if err := os.WriteFile(loose, []byte("package loose\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	openedKey := openedWindow(t, app, func() {
		if err := app.W.OpenedFilesSvc.TerminalOpen(bridge.OpenedFilesTerminalOpenArgs{TerminalID: "restart", Path: loose}); err != nil {
			t.Fatal(err)
		}
	})
	proofKey := openedWindow(t, app, func() { openProofWindow(t, app, f.taskID) })
	popup := openedWindow(t, app, func() {
		app.Clipboard.SetText("call back about the login")
		app.Shortcuts.Fire(t, model.DefaultCaptureHotkey)
	})
	if !strings.HasPrefix(popup, bridge.CaptureWindowKeyPrefix) {
		t.Fatalf("hotkey opened %s, want a capture popup", popup)
	}
	want := []string{reviewKey, filesKey, openedKey, proofKey}

	app.Kill(t)
	app.Revive()
	stored := storedWindows(t, app)
	for _, key := range want {
		if !slices.Contains(stored, key) || !app.WindowMgr.Live(key) {
			t.Fatalf("restarted: %v lacks %s", stored, key)
		}
	}
	if slices.Contains(stored, popup) || app.WindowMgr.Live(popup) {
		t.Fatalf("restarted: %v still has the popup the shell closes", stored)
	}
	// The backend registers what it listed, so a kept window with an unsaved file holds its close.
	unsaved := func(key string, n int) {
		t.Helper()
		if err := app.W.Lifecycle.SetUnsaved(bridge.LifecycleSetUnsavedArgs{WindowKey: key, Count: n}); err != nil {
			t.Fatal(err)
		}
	}
	for _, key := range want {
		unsaved(key, 1)
		if action := app.WindowMgr.Close(t, key); action != hostcall.CloseHeld {
			t.Fatalf("close of %s answered %+v, want held", key, action)
		}
		unsaved(key, 0)
	}
	// A window the backend does not know is held all the same while it has unsaved files.
	for n, action := range map[int]hostcall.CloseAction{1: hostcall.CloseHeld, 0: hostcall.CloseClose} {
		unsaved("unknown", n)
		if got := app.WindowMgr.Close(t, "unknown"); got != action {
			t.Fatalf("close of an unknown window with %d unsaved answered %+v, want %v", n, got, action)
		}
	}

	app.Restart()
	stored = storedWindows(t, app)
	for _, key := range want {
		if slices.Contains(stored, key) || app.WindowMgr.Live(key) {
			t.Fatalf("fresh start: %v still has %s", stored, key)
		}
	}
}
