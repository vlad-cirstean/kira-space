package adeflow_test

import (
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Contract link-intake: tests/ui/capture.spec.ts and ade-v2-add.spec.ts read these; the popup
// focus keys come from captureflow.
const linkIntake = "link-intake"

const (
	issueURL   = "https://github.com/acme/api/issues/7"
	issueTitle = "Export fails on empty rows"
)

// press copies text, presses the hotkey and returns the popup key and its item.
func (f *hostLinkFixture) press(t *testing.T, text string) (string, bridge.CaptureItem) {
	t.Helper()
	f.app.Clipboard.SetText(text)
	f.app.Shortcuts.Fire(t, model.DefaultCaptureHotkey)
	opened := f.app.WindowMgr.OpenedPopups
	key := opened[len(opened)-1]
	item, err := f.app.W.Capture.WindowItem(ctx, bridge.CaptureWindowArgs{WindowKey: key})
	if err != nil || item == nil {
		t.Fatalf("WindowItem = %+v, %v", item, err)
	}
	return key, *item
}

func (f *hostLinkFixture) confirm(t *testing.T, key string, it bridge.CaptureItem) bridge.CaptureResult {
	t.Helper()
	res, err := f.app.W.Capture.Confirm(ctx, bridge.CaptureConfirmArgs{WindowKey: key, ItemID: it.ID, Title: it.Title})
	if err != nil {
		t.Fatalf("Confirm = %v", err)
	}
	return res
}

func wantLinked(t *testing.T, what string, task adewire.Task, title, hostURL, kind string) {
	t.Helper()
	if task.Title != title || task.HostURL != hostURL || task.HostLink == nil || task.HostLink.Kind != kind {
		t.Errorf("%s: task = title %q hostUrl %q hostLink %+v, want %q %q %s", what, task.Title, task.HostURL, task.HostLink, title, hostURL, kind)
	}
}

func TestLinkIntakeGitHubIssue(t *testing.T) {
	f := newHostLinkFixture(t, false)
	app := f.app
	forms := []struct{ name, text string }{
		{"canonical", issueURL},
		{"http", "http://github.com/acme/api/issues/7"},
		{"www", "https://www.github.com/acme/api/issues/7"},
		{"host case", "https://GitHub.com/acme/api/issues/7"},
		{"scheme-less", "github.com/acme/api/issues/7"},
		{"angle brackets", "<" + issueURL + ">"},
		{"query and fragment", issueURL + "?x=1#issuecomment-1"},
		{"short ref", "acme/api#7"},
	}
	for _, c := range forms {
		t.Run(c.name, func(t *testing.T) {
			key, it := f.press(t, c.text)
			if it.Kind != bridge.CaptureKindIssue || it.Label != "Issue #7 acme/api" {
				t.Fatalf("hotkey item = %+v", it)
			}
			if c.name == "canonical" {
				app.Contract(t, linkIntake, "CaptureService.WindowItem#githubIssue", it, flowharness.Mask("id"))
				app.Contract(t, linkIntake, "args:CaptureService.Confirm#githubIssue", bridge.CaptureConfirmArgs{
					WindowKey: key, ItemID: it.ID, Title: it.Title,
				}, flowharness.Mask("windowKey", "itemId"))
			}
			res := f.confirm(t, key, it)
			if res.Notice != "" || !slices.Contains(app.WindowMgr.Closed, key) {
				t.Fatalf("Confirm = %+v, closed %v", res, app.WindowMgr.Closed)
			}
			if c.name == "canonical" {
				app.Contract(t, linkIntake, "CaptureService.Confirm#githubIssue", res, flowharness.Mask("taskId"))
			}
			hot := taskOf(t, board(t, app), res.TaskID)
			wantLinked(t, "hotkey", hot, issueTitle, issueURL, "issue")
			if len(hot.BranchIDs) != 0 {
				t.Errorf("hotkey: issue task has branches %v", hot.BranchIDs)
			}

			args := adewire.CreateTaskArgs{
				Title: "", LinkText: c.text, Notes: "", CodeRepoIDs: []string{}, Bases: map[string]adewire.BaseChoice{},
				Day: str("2026-09-22"), Kind: "task",
			}
			if c.name == "canonical" {
				app.Contract(t, linkIntake, "args:AdeTaskService.CreateTask#githubIssue", args)
			}
			created, err := app.W.AdeTask.CreateTask(ctx, args)
			if err != nil {
				t.Fatalf("CreateTask = %v", err)
			}
			wantLinked(t, "new task", taskOf(t, board(t, app), created.ID), issueTitle, issueURL, "issue")

			capArgs := adewire.CaptureTaskArgs{Title: c.text}
			if c.name == "canonical" {
				app.Contract(t, linkIntake, "args:AdeTaskService.CaptureTask#githubLink", capArgs)
			}
			captured, err := app.W.AdeTask.CaptureTask(ctx, capArgs)
			if err != nil {
				t.Fatalf("CaptureTask = %v", err)
			}
			wantLinked(t, "capture box", taskOf(t, board(t, app), captured.ID), issueTitle, issueURL, "issue")
		})
	}
}

func str(s string) *string { return &s }

// A short reference names an issue until GitHub says it is a pull request.
func TestLinkIntakeShortRefPR(t *testing.T) {
	f := newHostLinkFixture(t, false)
	key, it := f.press(t, "acme/api#11")
	if it.Kind != bridge.CaptureKindIssue {
		t.Fatalf("offline kind = %q, want issue", it.Kind)
	}
	res := f.confirm(t, key, it)
	if res.Notice != "" {
		t.Fatalf("Confirm notice = %q", res.Notice)
	}
	b := board(t, f.app)
	task := taskOf(t, b, res.TaskID)
	wantLinked(t, "short ref", task, "Fix login", "https://github.com/acme/api/pull/11", "changeRequest")
	if len(task.BranchIDs) != 1 {
		t.Fatalf("branches = %v, want the review branch", task.BranchIDs)
	}
	i := slices.IndexFunc(b.Branches, func(x adewire.Branch) bool { return x.ID == task.BranchIDs[0] })
	if i < 0 || b.Branches[i].Name != "feat/login" {
		t.Fatalf("branch = %+v", b.Branches)
	}
}

func TestLinkIntakeFallbackTitle(t *testing.T) {
	f := newHostLinkFixture(t, false)
	created, err := f.app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{LinkText: "https://github.com/acme/api/issues/8"})
	if err != nil {
		t.Fatalf("CreateTask = %v", err)
	}
	wantLinked(t, "no host title", taskOf(t, board(t, f.app), created.ID), "acme/api#8", "https://github.com/acme/api/issues/8", "issue")
}

func TestLinkIntakeEnterprise(t *testing.T) {
	f := newHostLinkFixture(t, false, "ghe.acme.test")
	// Link readers are offline: the first read of an unseen enterprise host is plain text and
	// starts the background `gh auth status`; once that lands the host is claimed.
	const link = "https://ghe.acme.test/acme/api/issues/3"
	key, it := f.press(t, link)
	for deadline := time.Now().Add(10 * time.Second); it.Kind != bridge.CaptureKindIssue && time.Now().Before(deadline); {
		time.Sleep(50 * time.Millisecond)
		key, it = f.press(t, link)
	}
	if it.Kind != bridge.CaptureKindIssue || it.Label != "Issue #3 acme/api" {
		t.Fatalf("item = %+v", it)
	}
	res := f.confirm(t, key, it)
	task := taskOf(t, board(t, f.app), res.TaskID)
	if task.HostLink == nil || task.HostURL != "https://ghe.acme.test/acme/api/issues/3" {
		t.Fatalf("task = %+v", task)
	}
}

func TestLinkIntakeRefusals(t *testing.T) {
	f := newHostLinkFixture(t, false)
	const ci = "https://ci.example.com/job/BUILD-42"
	_, err := f.app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "CI", LinkText: ci})
	if err == nil || !strings.Contains(err.Error(), "Not an issue or pull request link") {
		t.Fatalf("New task refusal = %v, want linkNotTracker", err)
	}
	captured, err := f.app.W.AdeTask.CaptureTask(ctx, adewire.CaptureTaskArgs{Title: ci})
	if err != nil {
		t.Fatalf("CaptureTask = %v", err)
	}
	if got := taskOf(t, board(t, f.app), captured.ID); got.Title != ci || got.HostURL != "" {
		t.Fatalf("plain capture = %+v", got)
	}
}
