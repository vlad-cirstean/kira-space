package adeflow_test

import (
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// task panel; contract ade-task-panel: tests/ui/ade-v2-task-panel.spec.ts. Session ids show as
// <id:N> placeholders.

const (
	tpScenario = "ade-task-panel"
	tpRunbook  = "https://wiki.example/runbook"
	tpOther    = "https://wiki.example/other"
)

var tpMask = flowharness.Mask("id", "createdAt", "updatedAt", "taskId", "ref")

func draftOf(hs []adewire.Handover) (adewire.Handover, bool) {
	for _, h := range hs {
		if h.State == "draft" {
			return h, true
		}
	}
	return adewire.Handover{}, false
}

func TestTaskPanelOrigins(t *testing.T) {
	dir := t.TempDir()
	flag := func(n string) string { return filepath.Join(dir, n) }
	forge := fakehost.New()
	forge.AddChangeRequest(githost.ChangeRequest{
		Number: 7, Title: "Fix login", State: "open", HeadRef: "feat/api-work", HeadOwner: "acme", BaseRef: "main", URL: artPRURL,
	})
	forge.SetChecksState(7, "FAILURE")
	app := flowharness.New(t, flowharness.WithGitHost(anyRemoteForge{forge}), flowharness.WithoutGh(), flowharness.WithTrackerGrace(time.Second))
	// Call 1 is the first session; 2 its resume.
	claude(app, map[string][]fakeagent.Action{"*": {
		{WaitBefore: flag("go1"), WaitFile: flag("hold1")},
		{WaitBefore: flag("go2"), WaitFile: flag("hold2")},
	}})
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	task := createTask(t, app, "Fix login", rec.ID)
	br := branchOf(t, board(t, app), task.ID, rec.ID)
	app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})

	// A TUI session's handover draft and reported artifact name that session.
	first := app.LaunchAgentOn(t, task.ID, rec.ID, "feat/api-work")
	// The branch exists on the remote the fake host answers for.
	br = branchOf(t, board(t, app), task.ID, rec.ID)
	gitOut(t, br.Worktree, "push", "-q", "origin", "feat/api-work")
	openLaunch(t, app, first)
	waitSession(t, app, first.SessionID, "running")
	dfWrite(t, dfFolder(t, app, task.ID), "handovers/draft-step.md", "Form wired.")
	dfWrite(t, dfFolder(t, app, task.ID), "links.yaml", linksYAML("", artItem("link", "Runbook", tpRunbook, "")))
	if err := os.WriteFile(flag("go1"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	var draft adewire.Handover
	testx.WaitUntil(t, waitFor, func() bool {
		var ok bool
		draft, ok = draftOf(handovers(t, app, task.ID))
		return ok
	})
	if draft.SessionID != first.SessionID {
		t.Fatalf("draft sessionId = %q, want the launch session %q", draft.SessionID, first.SessionID)
	}
	var runbook adewire.Artifact
	testx.WaitUntil(t, waitFor, func() bool {
		runbook, _ = findArtifact(artifactsOf(t, app, task.ID), "link", "Runbook")
		return runbook.ID != ""
	})
	if runbook.SessionID != first.SessionID || runbook.Source != "agent" {
		t.Fatalf("reported artifact = %+v, want sessionId %q", runbook, first.SessionID)
	}

	// A resumed session keeps its id, so its next draft still names it.
	if err := os.WriteFile(flag("hold1"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	waitSession(t, app, first.SessionID, "stopped")
	again, err := app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: first.SessionID})
	if err != nil {
		t.Fatal(err)
	}
	if again.SessionID != first.SessionID {
		t.Fatalf("resume session = %q, want %q", again.SessionID, first.SessionID)
	}
	openLaunch(t, app, again)
	waitSession(t, app, again.SessionID, "running")
	dfWrite(t, dfFolder(t, app, task.ID), "handovers/draft-step.md", "Form wired; tests missing.")
	if err := os.WriteFile(flag("go2"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		d, ok := draftOf(handovers(t, app, task.ID))
		draft = d
		return ok && d.Body == "Form wired; tests missing."
	})
	if draft.SessionID != first.SessionID {
		t.Fatalf("resumed draft sessionId = %q, want %q", draft.SessionID, first.SessionID)
	}
	hs := handovers(t, app, task.ID)
	app.Contract(t, tpScenario, "AdeTaskService.Handovers", adewire.HandoversResult{Handovers: hs}, tpMask)

	// A user add of a reported URL is known, leaving the agent row; another URL has no session.
	keptRes, err := app.W.AdeTask.AddLink(ctx, adewire.AddLinkArgs{TaskID: task.ID, Text: "Runbook " + tpRunbook})
	if err != nil || keptRes.Filed != "known" {
		t.Fatalf("re-add = %+v, %v, want known", keptRes, err)
	}
	if kept, _ := findArtifact(artifactsOf(t, app, task.ID), "link", "Runbook"); kept.SessionID != first.SessionID || kept.Source != "agent" {
		t.Fatalf("row after re-add = %+v, want sessionId %q and agent source kept", kept, first.SessionID)
	}
	otherRes, err := app.W.AdeTask.AddLink(ctx, adewire.AddLinkArgs{TaskID: task.ID, Text: "Other " + tpOther})
	other := otherRes.Artifact
	if err != nil || other == nil || other.SessionID != "" || other.Source != "user" {
		t.Fatalf("user add = %+v, %v, want no session", otherRes, err)
	}

	// Rename a stored row; a detected id and an empty text refuse.
	renamed, err := app.W.AdeTask.EditLink(ctx, adewire.EditLinkArgs{TaskID: task.ID, Slot: "stored", ID: other.ID, Text: "  Other docs  "})
	if err != nil || renamed.Artifact == nil || renamed.Artifact.Title != "Other docs" || renamed.Artifact.ID != other.ID {
		t.Fatalf("EditLink = %+v, %v", renamed, err)
	}
	if _, err := app.W.AdeTask.EditLink(ctx, adewire.EditLinkArgs{TaskID: task.ID, Slot: "stored", ID: br.ID, Text: "x"}); err == nil {
		t.Fatal("EditLink accepted a detected id")
	}
	if _, err := app.W.AdeTask.EditLink(ctx, adewire.EditLinkArgs{TaskID: task.ID, Slot: "stored", ID: other.ID, Text: "  "}); err == nil {
		t.Fatal("EditLink accepted an empty text")
	}
	app.Contract(t, tpScenario, "AdeTaskService.Artifacts", artifactsOf(t, app, task.ID), tpMask)

	// The branch's change request carries its target and CI state.
	var found adewire.ChangeRequest
	testx.WaitUntil(t, waitFor, func() bool {
		prs, err := app.W.AdeTask.ChangeRequests(ctx)
		found = prs.Branches[br.ID]
		return err == nil && found.Number == 7
	})
	if found.BaseRef != "main" || found.ChecksState != "FAILURE" {
		t.Fatalf("change request = %+v, want baseRef main and checksState FAILURE", found)
	}
	prs, err := app.W.AdeTask.ChangeRequests(ctx)
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, tpScenario, "AdeTaskService.ChangeRequests", prs, tpMask)

	if err := os.WriteFile(flag("hold2"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
}
