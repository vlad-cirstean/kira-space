package adeflow_test

import (
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Review comment writes push a review event naming the session, so a second window refetches.
// Contract ade-review-step: tests/ui/ade-v2-review-step.spec.ts reads the event.
func TestReviewCommentPush(t *testing.T) {
	gate := filepath.Join(t.TempDir(), "gate")
	f := newReviewFx(t, "implementer",
		fakeagent.Action{Name: "done", Sh: rvImplement},
		fakeagent.Action{Name: "done", MCP: []fakeagent.MCPCall{rvReply("1", "renamed")}, WaitFile: gate})
	f.toReview(t, "feat/api-review-push")
	f.window(t)

	mark := f.app.Events.Mark()
	f.comment(t, 1, "rename this", "")
	ev := f.app.Events.WaitAfter(t, mark, adewire.ChannelReview, func(e flowtest.Event) bool {
		var re adewire.ReviewEvent
		e.Decode(t, &re)
		return re.GitRepoID == f.tgt.GitRepoID && re.Branch == f.tgt.Branch
	}, waitFor)
	f.app.ContractEvent(t, rvScenario, ev, flowharness.Mask("taskId", "gitRepoId", "branch"))

	if err := f.send("", ""); err != nil {
		t.Fatalf("SendReview: %v", err)
	}
	f.waitPhase(t, "working")
	mark = f.app.Events.Mark()
	if err := os.WriteFile(gate, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	f.waitPhase(t, "waiting")
	f.app.Events.WaitAfter(t, mark, adewire.ChannelReview, func(e flowtest.Event) bool {
		var re adewire.ReviewEvent
		e.Decode(t, &re)
		return re.GitRepoID == f.tgt.GitRepoID
	}, waitFor)
	if c := f.comments(t)[0]; c.State != "addressed" || c.Reply != "renamed" {
		t.Fatalf("comment after the reply = %+v", c)
	}
}

// A review step is refused for a host task, at creation and on a workflow switch.
func TestReviewStepHostRefusal(t *testing.T) {
	f := newHostFixture(t, nil, "")
	saveWorkflow(t, f.app, "rv", flowYAML("rv", agentStep("implement", "")+rvStep("implementer")))
	_, err := f.app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Review", CodeRepoIDs: []string{f.repoID}, WorkflowID: "rv", HostID: f.hostID})
	wantErr(t, err, notOnHostText("Review steps"))
	_, err = f.app.W.AdeTask.SetTaskWorkflow(ctx, adewire.SetTaskWorkflowArgs{TaskID: f.taskID, WorkflowID: "rv"})
	wantErr(t, err, notOnHostText("Review steps"))
	f.app.Contract(t, rvScenario, "error:AdeTaskService.SetTaskWorkflow#review-on-host", err.Error())
}

// Forwarding is refused while a round runs, and the round prompt shows each comment's
// projected line.
func TestReviewForwardDuringRound(t *testing.T) {
	gate := filepath.Join(t.TempDir(), "gate")
	f := newReviewFx(t, "implementer",
		fakeagent.Action{Name: "done", Sh: rvImplement},
		fakeagent.Action{Name: "done", MCP: []fakeagent.MCPCall{rvReply("1", "ok")}, WaitFile: gate})
	f.toReview(t, "feat/api-review-fwd")
	f.window(t)
	f.comment(t, 2, "second line", "")
	if err := f.send("", ""); err != nil {
		t.Fatalf("SendReview: %v", err)
	}
	f.waitPhase(t, "working")
	_, err := f.app.W.AdeTask.ForwardReviewComments(ctx, adewire.ForwardReviewArgs{BranchID: f.br.ID})
	if err == nil {
		t.Fatal("ForwardReviewComments accepted during a live round")
	}
	f.app.Contract(t, rvScenario, "error:AdeTaskService.ForwardReviewComments#round-live", err.Error())
	if err := os.WriteFile(gate, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	f.waitPhase(t, "waiting")
	if prompt := fakeFile(t, f.app, "api-2.prompt"); !strings.Contains(prompt, "r.txt:2") {
		t.Fatalf("round prompt lacks the comment line:\n%s", prompt)
	}
}

// A lost round whose comments the user settled meanwhile starts no fallback agent; the round
// stays stopped, offering Resume, with the review on the new-session route.
func TestReviewFallbackSkippedWithoutOpenComments(t *testing.T) {
	gate := filepath.Join(t.TempDir(), "gate")
	f := newReviewFx(t, "implementer",
		fakeagent.Action{Name: "done", Sh: rvImplement},
		fakeagent.Action{Name: "lost", WaitFile: gate})
	f.toReview(t, "feat/api-review-skip")
	f.window(t)
	c := f.comment(t, 1, "rename this", "")
	if err := f.send("", ""); err != nil {
		t.Fatalf("SendReview: %v", err)
	}
	f.waitPhase(t, "working")
	f.setState(t, c.ID, "addressed")
	if err := os.WriteFile(gate, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	var st adewire.ReviewStepState
	testx.WaitUntil(t, waitFor, func() bool {
		st = f.step(t)
		return st.Route == "new" && st.Run != nil && st.Run.Review != nil && st.Run.Review.Phase == "stuck"
	})
	if st.Round != nil && st.Round.Fallback {
		t.Fatalf("round = %+v, want no fallback round", st.Round)
	}
	if files, _ := filepath.Glob(filepath.Join(f.app.FakeDir, "*-3.args")); len(files) > 0 {
		t.Fatalf("a third agent started: %v", files)
	}
	if got := f.comments(t); len(got) != 1 || got[0].State != "addressed" {
		t.Fatalf("comments = %+v, want the settled one untouched", got)
	}
}

// Archive hands the comments to the branch row and unpins the session so Purge drops it; restore
// pins the session again, so Purge keeps it.
func TestReviewArchiveUnpinsRestorePins(t *testing.T) {
	f := newReviewFx(t, "implementer", fakeagent.Action{Name: "done", Sh: rvImplement})
	f.toReview(t, "feat/api-review-pin")
	f.window(t)
	f.comment(t, 1, "keep me", "")
	store := f.app.W.Git.Registry().Review
	repoID, branch := f.tgt.GitRepoID, f.tgt.Branch
	has := func() bool {
		bs, err := store.Branches(ctx, repoID)
		if err != nil {
			t.Fatal(err)
		}
		return slices.Contains(bs, branch)
	}

	if err := store.Purge(ctx, repoID, branch); err != nil || !has() {
		t.Fatalf("Purge of a live task's session: err %v, present %v, want it kept", err, has())
	}
	args := adewire.TaskArgs{TaskID: f.taskID}
	if err := f.app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: f.taskID}); err != nil {
		t.Fatalf("ArchiveTask: %v", err)
	}
	if err := store.Purge(ctx, repoID, branch); err != nil || has() {
		t.Fatalf("Purge after archive: err %v, present %v, want the session dropped", err, has())
	}
	if _, err := f.app.W.AdeTask.RestoreTask(ctx, args); err != nil {
		t.Fatalf("RestoreTask: %v", err)
	}
	if err := store.Purge(ctx, repoID, branch); err != nil || !has() {
		t.Fatalf("Purge after restore: err %v, present %v, want the session kept", err, has())
	}
}
