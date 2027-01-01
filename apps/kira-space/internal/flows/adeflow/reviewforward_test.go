package adeflow_test

import (
	"path/filepath"
	"strconv"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitsession"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Backend half of forwarding review comments; contract ade-review-forward.
func TestReviewForwardComments(t *testing.T) {
	f := newTaskFixture(t, []fakeagent.Action{{Name: "done"}})
	f.run(t, "feat/api-review-forward")
	br := branchOf(t, board(t, f.app), f.taskID, f.repoID)
	writeIn(t, br.Worktree, "r.txt", "one\ntwo\nthree\n")
	gitOut(t, br.Worktree, "add", "r.txt")
	gitOut(t, br.Worktree, "commit", "-q", "-m", "implement")

	tgt := openReviewTarget(t, f.app, br.ID)
	gs := f.app.OpenGitStream()
	var init gitrpc.AppInitResult
	gs.MustRequest("app.init", nil, &init)
	var opened gitrpc.RepoOpenResult
	gs.MustRequest("repo.open", gitrpc.RepoOpenParams{Path: filepath.Join(f.app.Work, "api")}, &opened)
	// The commit above bypasses the app; refs.list serves a cache the repo watcher drops async.
	tip := gitOut(t, br.Worktree, "rev-parse", "HEAD")
	testx.WaitUntil(t, waitFor, func() bool {
		refs := wirestream.GitCall[gitsession.RefsResult](t, gs, "refs.list", gitrpc.RefsListParams{RepoID: tgt.GitRepoID})
		for _, b := range refs.Branches {
			if b.ShortName == tgt.Branch {
				return b.ObjectID == tip
			}
		}
		return false
	})
	// Comment ids are random; the recorded ones count in order of creation.
	var ids []flowtest.ContractOption
	comment := func(line int, body, kind string) gitsession.CommentEntry {
		var res gitrpc.ReviewCommentAddResult
		gs.MustRequest("review.comment.add", gitrpc.ReviewCommentAddParams{
			RepoID: tgt.GitRepoID, Branch: tgt.Branch, Path: "r.txt", At: gitOut(t, br.Worktree, "rev-parse", "HEAD"),
			Range: lineRange(line), Body: body, Kind: kind,
		}, &res)
		ids = append(ids, flowtest.Replace(res.Comment.ID, strconv.Itoa(len(ids)+1)))
		return res.Comment
	}
	comments := func() []gitsession.CommentEntry {
		var res gitsession.CommentListResult
		gs.MustRequest("review.comment.list", gitrpc.ReviewCommentListParams{RepoID: tgt.GitRepoID, Branch: tgt.Branch}, &res)
		return res.Comments
	}
	comment(1, "rename this", "")
	comment(3, "why twice?", "question")
	done := comment(2, "already handled", "")
	var set gitrpc.ReviewCommentSetStateResult
	gs.MustRequest("review.comment.setState", gitrpc.ReviewCommentSetStateParams{RepoID: tgt.GitRepoID, Branch: tgt.Branch, ID: done.ID, State: "addressed"}, &set)

	args := adewire.ForwardReviewArgs{BranchID: br.ID}
	f.app.Contract(t, "ade-review-forward", "args:AdeTaskService.ForwardReviewComments", args)
	copied, err := f.app.W.AdeTask.ReviewForwardText(ctx, adewire.BranchArgs{BranchID: br.ID})
	if err != nil || !strings.Contains(copied.Text, "rename this") || !strings.Contains(copied.Text, "why twice?") ||
		strings.Contains(copied.Text, "already handled") {
		t.Fatalf("ReviewForwardText = %q, %v, want the two open comments", copied.Text, err)
	}
	f.app.Contract(t, "ade-review-forward", "AdeTaskService.ReviewForwardText", copied, ids...)
	for _, c := range comments() {
		if c.SentAt != nil {
			t.Fatalf("ReviewForwardText stamped comment %s sent", c.ID)
		}
	}

	res, err := f.app.W.AdeTask.ForwardReviewComments(ctx, args)
	if err != nil || res.Count != 2 {
		t.Fatalf("ForwardReviewComments = %+v, %v, want 2 comments", res, err)
	}
	f.app.Contract(t, "ade-review-forward", "AdeTaskService.ForwardReviewComments", res)
	requests := func(kind string) []adewire.TimelineEvent {
		tl, err := f.app.W.AdeTask.Timeline(ctx, adewire.TaskArgs{TaskID: f.taskID})
		if err != nil {
			t.Fatal(err)
		}
		var out []adewire.TimelineEvent
		for _, ev := range tl.Events {
			if ev.Kind == adewire.EventMessage && ev.Request == kind {
				out = append(out, ev)
			}
		}
		return out
	}
	posted := requests(adewire.RequestReview)
	if len(posted) != 1 || posted[0].Count != 2 || posted[0].BranchID != br.ID ||
		!strings.Contains(posted[0].Text, strings.TrimSpace(copied.Text)) || strings.Contains(posted[0].Text, "already handled") {
		t.Fatalf("review requests = %+v, want one carrying the two open comments", posted)
	}
	kept := comments()
	if len(kept) != 3 {
		t.Fatalf("comments after the send = %+v, want all three kept", kept)
	}
	for _, c := range kept {
		if sent := c.SentAt != nil; sent != (c.ID != done.ID) {
			t.Fatalf("comment %s sent = %v after the send", c.ID, sent)
		}
	}
	f.app.Contract(t, "ade-review-forward", "git:review.comment.list#forwarded", gitsession.CommentListResult{Comments: kept},
		append(ids, flowtest.Mask("at", "createdAt", "anchorSha", "sentAt"))...)
	if _, err := f.app.W.AdeTask.ForwardReviewComments(ctx, args); err == nil {
		t.Fatal("Send succeeded with nothing unsent")
	}
	if threads, err := f.app.W.AdeTask.TaskReviewComments(ctx, adewire.TaskArgs{TaskID: f.taskID}); err != nil ||
		len(threads.Branches) != 1 || threads.Branches[0].Unsent != 0 || len(threads.Branches[0].Comments) != 3 {
		t.Fatalf("TaskReviewComments = %+v, %v, want the three comments, none unsent", threads, err)
	}

	args.Approve = true
	if res, err := f.app.W.AdeTask.ForwardReviewComments(ctx, args); err != nil || res.Count != 0 {
		t.Fatalf("approve = %+v, %v, want an approval with no comments", res, err)
	}
	if got := requests(adewire.RequestApprove); len(got) != 1 || !strings.Contains(got[0].Text, "I approve") {
		t.Fatalf("approve requests = %+v", got)
	}
}
