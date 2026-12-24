package adeflow_test

import (
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appboot"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/openedfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/proof"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// A backend that replaces a crashed one keeps the rows of windows never restored after a quit.
func TestFirstWindowsAfterRestart(t *testing.T) {
	f, br := doneFixture(t, "feat/api-restart")
	app, repos := f.app, f.app.Repos()
	openReviewTarget(t, app, br.ID)
	reviewKey := app.WindowMgr.Opened[len(app.WindowMgr.Opened)-1].Key
	added := []string{
		bridge.CaptureWindowKeyPrefix + "1",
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
	got = listed(false)
	for _, key := range want {
		if slices.Contains(got, key) {
			t.Fatalf("fresh start: %v still has %s", got, key)
		}
	}
}
