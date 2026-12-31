package adeflow_test

import (
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func countedIDs(t *testing.T, mint *func() string, prefix string) {
	t.Helper()
	orig, n := *mint, 0
	*mint = func() string { n++; return prefix + strconv.Itoa(n) }
	t.Cleanup(func() { *mint = orig })
}

// Backend half of review comment threads; contract ade-review-threads.
func TestReviewCommentThreads(t *testing.T) {
	countedIDs(t, &gitreview.NewCommentID, "")
	countedIDs(t, &gitreview.NewReplyID, "r")

	hold := filepath.Join(t.TempDir(), "go")
	reply := func(id, text string, resolve bool) fakeagent.MCPCall {
		return stateCall("comment.reply", map[string]any{"id": id, "text": text, "resolve": resolve})
	}
	f := newTaskFixture(t, []fakeagent.Action{{WaitFile: hold, MCPAfter: []fakeagent.MCPCall{
		reply("1", "Renamed it.", true),                 // 1: the owner edited the comment after the send
		reply("2", "Retries cover a flaky net.", false), // 2: stays open
		reply("3", "Dropped the line.", true),           // 3: resolved
		reply("4", "Already gone.", true),               // 4: the owner resolved it first
		reply("5", "Not mine.", true),                   // 5: another task's comment
		reply("404", "Who?", true),                      // 6: unknown
		reply("3", "  ", true),                          // 7: empty
	}}, {WaitFile: filepath.Join(t.TempDir(), "never")}})
	app := f.app
	f.start(t, "feat/api-threads")
	br := branchOf(t, board(t, app), f.taskID, f.repoID)

	other := createTask(t, app, "Other", f.repoID)
	f.app.OpenLaunch(t, app.LaunchAgentOn(t, other.ID, f.repoID, "feat/api-other"))
	otherBr := branchOf(t, board(t, app), other.ID, f.repoID)

	gs := app.OpenGitStream()
	gs.MustRequest("app.init", nil, &gitrpc.AppInitResult{})
	gs.MustRequest("repo.open", gitrpc.RepoOpenParams{Path: filepath.Join(app.Work, "api")}, &gitrpc.RepoOpenResult{})

	commit := func(br adewire.Branch) *adewire.ReviewWindowTarget {
		t.Helper()
		writeIn(t, br.Worktree, "r.txt", "one\ntwo\nthree\nfour\n")
		gitOut(t, br.Worktree, "add", "r.txt")
		gitOut(t, br.Worktree, "commit", "-q", "-m", "implement")
		tgt := openReviewTarget(t, app, br.ID)
		// The commit bypasses the app; refs.list serves a cache the repo watcher drops async.
		tip := gitOut(t, br.Worktree, "rev-parse", "HEAD")
		testx.WaitUntil(t, waitFor, func() bool {
			refs := flowharness.GitCall[gitsession.RefsResult](t, gs, "refs.list", gitrpc.RefsListParams{RepoID: tgt.GitRepoID})
			return slices.ContainsFunc(refs.Branches, func(b porcelain.RefRow) bool {
				return b.ShortName == tgt.Branch && b.ObjectID == tip
			})
		})
		return tgt
	}
	tgt, otherTgt := commit(br), commit(otherBr)

	add := func(tg *adewire.ReviewWindowTarget, wt string, line int, body, kind string) {
		t.Helper()
		gs.MustRequest("review.comment.add", gitrpc.ReviewCommentAddParams{
			RepoID: tg.GitRepoID, Branch: tg.Branch, Path: "r.txt", At: gitOut(t, wt, "rev-parse", "HEAD"),
			Range: lineRange(line), Body: body, Kind: kind,
		}, &gitrpc.ReviewCommentAddResult{})
	}
	add(tgt, br.Worktree, 1, "rename this", "")
	add(tgt, br.Worktree, 2, "why twice?", "question")
	add(tgt, br.Worktree, 3, "drop this log line", "")
	add(tgt, br.Worktree, 4, "typo", "")
	add(otherTgt, otherBr.Worktree, 1, "theirs", "")

	list := func() map[string]gitsession.CommentEntry {
		t.Helper()
		res := flowharness.GitCall[gitsession.CommentListResult](t, gs, "review.comment.list",
			gitrpc.ReviewCommentListParams{RepoID: tgt.GitRepoID, Branch: tgt.Branch})
		out := map[string]gitsession.CommentEntry{}
		for _, c := range res.Comments {
			out[c.ID] = c
		}
		return out
	}
	setState := func(id, state string) {
		t.Helper()
		gs.MustRequest("review.comment.setState",
			gitrpc.ReviewCommentSetStateParams{RepoID: tgt.GitRepoID, Branch: tgt.Branch, ID: id, State: state},
			&gitrpc.ReviewCommentSetStateResult{})
	}
	threads := func() adewire.TaskReviewComments {
		t.Helper()
		res, err := app.W.AdeTask.TaskReviewComments(ctx, adewire.TaskArgs{TaskID: f.taskID})
		if err != nil {
			t.Fatal(err)
		}
		return res
	}

	send := adewire.ForwardReviewArgs{BranchID: br.ID}
	if res, err := app.W.AdeTask.ForwardReviewComments(ctx, send); err != nil || res.Count != 4 {
		t.Fatalf("ForwardReviewComments = %+v, %v, want 4 comments", res, err)
	}
	gs.MustRequest("review.comment.edit", gitrpc.ReviewCommentEditParams{
		RepoID: tgt.GitRepoID, Branch: tgt.Branch, ID: "1", Body: "rename this to isValid", Kind: "change",
	}, &gitrpc.ReviewCommentEditResult{})
	setState("4", "addressed")
	writeIn(t, filepath.Dir(hold), filepath.Base(hold), "go")

	item := func(n int) map[string]any {
		t.Helper()
		r, errText := stateReply(t, app, "mcp-comment.reply-"+strconv.Itoa(n)+".json")
		if errText != "" {
			t.Fatalf("comment.reply %d: MCP error %q", n, errText)
		}
		return replyItem(t, r)
	}
	for n, want := range map[int]string{
		1: "Not resolved: the user changed it. It comes back with the next review.",
		2: "Stays open for the user.",
		3: "Reply stored; comment resolved.",
		4: "Reply stored.",
	} {
		if it := item(n); it["status"] != "done" || it["message"] != want {
			t.Errorf("comment.reply %d = %v, want done: %s", n, it, want)
		}
	}
	for _, n := range []int{5, 6} {
		if it := item(n); it["status"] != "invalid" || !strings.Contains(it["message"].(string), "No review comment with this id") {
			t.Errorf("comment.reply %d = %v, want invalid: no such comment", n, it)
		}
	}
	if it := item(7); it["status"] != "invalid" || !strings.Contains(it["message"].(string), "8192 bytes") {
		t.Errorf("empty comment.reply = %v, want invalid naming the limit", it)
	}

	got := list()
	for id, want := range map[string]struct {
		state string
		sent  bool
		body  string
	}{
		"1": {"open", false, "Renamed it."},
		"2": {"open", true, "Retries cover a flaky net."},
		"3": {"addressed", true, "Dropped the line."},
		"4": {"addressed", true, "Already gone."},
	} {
		c := got[id]
		if c.State != want.state || (c.SentAt != nil) != want.sent || len(c.Replies) != 1 || c.Replies[0].Author != "agent" || c.Replies[0].Body != want.body {
			t.Errorf("comment %s = %+v, want %+v", id, c, want)
		}
	}
	masks := flowharness.Mask("at", "createdAt", "anchorSha", "sentAt", "gitRepoId")
	f.app.Contract(t, "ade-review-threads", "git:review.comment.list#replied", flowharness.GitCall[gitsession.CommentListResult](t, gs,
		"review.comment.list", gitrpc.ReviewCommentListParams{RepoID: tgt.GitRepoID, Branch: tgt.Branch}), flowharness.Mask("at", "createdAt", "anchorSha", "sentAt"))
	args := adewire.TaskArgs{TaskID: f.taskID}
	f.app.Contract(t, "ade-review-threads", "args:AdeTaskService.TaskReviewComments", args)
	answered := threads()
	if len(answered.Branches) != 1 || answered.Branches[0].Unsent != 1 || answered.Branches[0].SendBlocked != "" {
		t.Fatalf("threads = %+v, want one branch with one unsent comment", answered)
	}
	f.app.Contract(t, "ade-review-threads", "AdeTaskService.TaskReviewComments", answered, masks)

	// The owner reopens a resolved comment: it goes out again under its id, replies included.
	setState("3", "open")
	if c := list()["3"]; c.State != "open" || c.SentAt != nil {
		t.Fatalf("reopened comment = %+v, want open and unsent", c)
	}
	copied, err := app.W.AdeTask.ReviewForwardText(ctx, adewire.BranchArgs{BranchID: br.ID})
	if err != nil || !strings.Contains(copied.Text, "id 3 change") || !strings.Contains(copied.Text, "You: Dropped the line.") ||
		!strings.Contains(copied.Text, "comment.reply") || strings.Contains(copied.Text, "id 2 ") {
		t.Fatalf("ReviewForwardText = %q, %v, want the reopened and edited comments with the reply", copied.Text, err)
	}
	if res, err := app.W.AdeTask.ForwardReviewComments(ctx, send); err != nil || res.Count != 2 {
		t.Fatalf("second send = %+v, %v, want the edited and the reopened comment", res, err)
	}

	gitReply := flowharness.GitCall[gitrpc.ReviewCommentReplyResult](t, gs, "review.comment.reply",
		gitrpc.ReviewCommentReplyParams{RepoID: tgt.GitRepoID, Branch: tgt.Branch, ID: "2", Body: "Once is enough."})
	if c := gitReply.Comment; c.State != "open" || c.SentAt != nil || len(c.Replies) != 2 || c.Replies[1].Author != "user" {
		t.Fatalf("review.comment.reply = %+v, want the comment reopened with the owner's reply", c)
	}
}
