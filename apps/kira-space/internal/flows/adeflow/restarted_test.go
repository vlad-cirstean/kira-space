package adeflow_test

import (
	"context"
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appboot"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/openedfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/proof"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostadapter"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// shellStub answers every host call: the shell already has the windows.
type shellStub struct{}

func (shellStub) Call(context.Context, string, any, any) error { return nil }

// A backend that replaces a crashed one keeps the rows of windows never restored after a quit.
func TestFirstWindowsAfterRestart(t *testing.T) {
	f, br := doneFixture(t, "feat/api-restart")
	app, repos := f.app, f.app.Repos()
	openReviewTarget(t, app, br.ID)
	reviewKey := app.WindowMgr.Opened[len(app.WindowMgr.Opened)-1].Key
	popup := bridge.CaptureWindowKeyPrefix + "1"
	if err := repos.Windows.Create(model.WindowRecord{Key: popup, Order: 99}); err != nil {
		t.Fatalf("create %s: %v", popup, err)
	}
	added := []string{
		openedfiles.WindowKeyPrefix + "1",
		ade.FilesWindowKeyPrefix + "1",
		proof.WindowKeyPrefix + "1",
	}
	for i, key := range added {
		if err := repos.Windows.Create(model.WindowRecord{Key: key, Order: 100 + i}); err != nil {
			t.Fatalf("create %s: %v", key, err)
		}
	}
	boot := &appboot.Boot{Repos: repos}
	listed := func(restarted bool) []string {
		got := []string{}
		for _, r := range boot.FirstWindows(restarted) {
			got = append(got, r.Key)
		}
		return got
	}

	want := append([]string{reviewKey}, added...)
	got := listed(true)
	for _, key := range want {
		if !slices.Contains(got, key) {
			t.Fatalf("restarted: %v lacks %s", got, key)
		}
	}
	if slices.Contains(got, popup) {
		t.Fatalf("restarted: %v still has the popup the shell closes", got)
	}
	// The backend registers what it listed, so a kept window with an unsaved file holds its close.
	windows := hostadapter.NewWindows(hostadapter.WindowsDeps{Host: shellStub{}, Lifecycle: shell.Lifecycle{
		Windows: app.W.Windows, CloseFlush: app.W.CloseFlush, Quitter: app.W.Quitter,
		Terminal: app.W.TermRegistry, Repo: repos.Windows, Ephemeral: boot.Ephemeral,
	}})
	for _, r := range boot.FirstWindows(true) {
		windows.Open(hostcall.WindowNormal, shell.ToWindowRecord(r.Key, r.Order, r.Bounds))
	}
	for _, key := range want {
		app.W.CloseFlush.SetUnsaved(key, 1)
		var answer any
		windows.Report(hostcall.WindowState{Event: hostcall.WindowClosing, Key: key}, func(v any) { answer = v })
		if answer != (hostcall.CloseAnswer{Action: hostcall.CloseHeld}) {
			t.Fatalf("close of %s answered %+v, want held", key, answer)
		}
		app.W.CloseFlush.Drop(key)
	}
	// A window the backend does not know is held all the same while it has unsaved files.
	for unsaved, action := range map[int]hostcall.CloseAction{1: hostcall.CloseHeld, 0: hostcall.CloseClose} {
		app.W.CloseFlush.SetUnsaved("unknown", unsaved)
		var answer any
		windows.Report(hostcall.WindowState{Event: hostcall.WindowClosing, Key: "unknown"}, func(v any) { answer = v })
		if answer != (hostcall.CloseAnswer{Action: action}) {
			t.Fatalf("close of an unknown window with %d unsaved answered %+v, want %v", unsaved, answer, action)
		}
	}

	got = listed(false)
	for _, key := range want {
		if slices.Contains(got, key) {
			t.Fatalf("fresh start: %v still has %s", got, key)
		}
	}
}
