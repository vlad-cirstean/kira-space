package adeflow_test

import (
	"encoding/json"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"testing"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/porcelain"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Backend half of review comment threads; contract ade-review-threads.
func TestReviewCommentThreads(t *testing.T) {
	f := newTaskFixture(t, []fakeagent.Action{{WaitFile: filepath.Join(t.TempDir(), "never")}})
	app := f.app
	session := f.start(t, "feat/api-threads")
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
			refs := wirestream.GitCall[gitsession.RefsResult](t, gs, "refs.list", gitrpc.RefsListParams{RepoID: tgt.GitRepoID})
			return slices.ContainsFunc(refs.Branches, func(b porcelain.RefRow) bool {
				return b.ShortName == tgt.Branch && b.ObjectID == tip
			})
		})
		return tgt
	}
	tgt, otherTgt := commit(br), commit(otherBr)

	// Comment and reply ids are random; the recorded ones count in order of creation.
	var commentIDs []string
	var recorded []flowtest.ContractOption
	add := func(tg *adewire.ReviewWindowTarget, wt string, line int, body, kind string) {
		t.Helper()
		var added gitrpc.ReviewCommentAddResult
		gs.MustRequest("review.comment.add", gitrpc.ReviewCommentAddParams{
			RepoID: tg.GitRepoID, Branch: tg.Branch, Path: "r.txt", At: gitOut(t, wt, "rev-parse", "HEAD"),
			Range: lineRange(line), Body: body, Kind: kind,
		}, &added)
		commentIDs = append(commentIDs, added.Comment.ID)
		recorded = append(recorded, flowtest.Replace(added.Comment.ID, strconv.Itoa(len(commentIDs))))
	}
	add(tgt, br.Worktree, 1, "rename this", "")
	add(tgt, br.Worktree, 2, "why twice?", "question")
	add(tgt, br.Worktree, 3, "drop this log line", "")
	add(tgt, br.Worktree, 4, "typo", "")
	add(otherTgt, otherBr.Worktree, 1, "theirs", "")
	// id is the comment created n-th, from 1.
	id := func(n int) string { return commentIDs[n-1] }

	list := func() map[string]gitsession.CommentEntry {
		t.Helper()
		res := wirestream.GitCall[gitsession.CommentListResult](t, gs, "review.comment.list",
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
		RepoID: tgt.GitRepoID, Branch: tgt.Branch, ID: id(1), Body: "rename this to isValid", Kind: "change",
	}, &gitrpc.ReviewCommentEditResult{})
	setState(id(4), "addressed")
	// The test replies as the task's agent session.
	grant, err := app.Test.AgentGrant(ctx, testseam.AgentGrantArgs{TaskID: f.taskID, SessionID: session.SessionID, Role: agentmcp.RoleOrchestrator, Space: true})
	if err != nil {
		t.Fatalf("AgentGrant: %v", err)
	}
	agent := app.AgentTools(grant)
	var replies []*mcp.CallToolResult
	for _, r := range []struct {
		id, text string
		resolve  bool
	}{
		{id(1), "Renamed it.", true},                 // 1: the owner edited the comment after the send
		{id(2), "Retries cover a flaky net.", false}, // 2: stays open
		{id(3), "Dropped the line.", true},           // 3: resolved
		{id(4), "Already gone.", true},               // 4: the owner resolved it first
		{id(5), "Not mine.", true},                   // 5: another task's comment
		{"404", "Who?", true},                        // 6: unknown
		{id(3), "  ", true},                          // 7: empty
	} {
		replies = append(replies, await(t, callTool(agent, "state", map[string]any{
			"action": "comment.reply", "args": map[string]any{"id": r.id, "text": r.text, "resolve": r.resolve},
		})))
	}

	item := func(n int) map[string]any {
		t.Helper()
		res := replies[n-1]
		if res.IsError {
			t.Fatalf("comment.reply %d: MCP error %q", n, resultText(res))
		}
		raw, err := json.Marshal(res.StructuredContent)
		if err != nil {
			t.Fatal(err)
		}
		var out map[string]any
		if err := json.Unmarshal(raw, &out); err != nil {
			t.Fatalf("comment.reply %d: %v\n%s", n, err, raw)
		}
		return replyItem(t, out)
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
		id(1): {"open", false, "Renamed it."},
		id(2): {"open", true, "Retries cover a flaky net."},
		id(3): {"addressed", true, "Dropped the line."},
		id(4): {"addressed", true, "Already gone."},
	} {
		c := got[id]
		if c.State != want.state || (c.SentAt != nil) != want.sent || len(c.Replies) != 1 || c.Replies[0].Author != "agent" || c.Replies[0].Body != want.body {
			t.Errorf("comment %s = %+v, want %+v", id, c, want)
		}
	}
	for n := 1; n <= 4; n++ {
		if c := got[id(n)]; len(c.Replies) == 1 {
			recorded = append(recorded, flowtest.Replace(c.Replies[0].ID, "r"+strconv.Itoa(n)))
		}
	}
	masks := append(slices.Clone(recorded), flowtest.Mask("at", "createdAt", "anchorSha", "sentAt", "gitRepoId"))
	f.app.Contract(t, "ade-review-threads", "git:review.comment.list#replied", wirestream.GitCall[gitsession.CommentListResult](t, gs,
		"review.comment.list", gitrpc.ReviewCommentListParams{RepoID: tgt.GitRepoID, Branch: tgt.Branch}), append(slices.Clone(recorded), flowtest.Mask("at", "createdAt", "anchorSha", "sentAt"))...)
	args := adewire.TaskArgs{TaskID: f.taskID}
	f.app.Contract(t, "ade-review-threads", "args:AdeTaskService.TaskReviewComments", args)
	answered := threads()
	if len(answered.Branches) != 1 || answered.Branches[0].Unsent != 1 || answered.Branches[0].SendBlocked != "" {
		t.Fatalf("threads = %+v, want one branch with one unsent comment", answered)
	}
	f.app.Contract(t, "ade-review-threads", "AdeTaskService.TaskReviewComments", answered, masks...)

	// The owner reopens a resolved comment: it goes out again under its id, replies included.
	setState(id(3), "open")
	if c := list()[id(3)]; c.State != "open" || c.SentAt != nil {
		t.Fatalf("reopened comment = %+v, want open and unsent", c)
	}
	copied, err := app.W.AdeTask.ReviewForwardText(ctx, adewire.BranchArgs{BranchID: br.ID})
	if err != nil || !strings.Contains(copied.Text, "id "+id(3)+" change") || !strings.Contains(copied.Text, "You: Dropped the line.") ||
		!strings.Contains(copied.Text, "comment.reply") || strings.Contains(copied.Text, "id "+id(2)+" ") {
		t.Fatalf("ReviewForwardText = %q, %v, want the reopened and edited comments with the reply", copied.Text, err)
	}
	if res, err := app.W.AdeTask.ForwardReviewComments(ctx, send); err != nil || res.Count != 2 {
		t.Fatalf("second send = %+v, %v, want the edited and the reopened comment", res, err)
	}

	gitReply := wirestream.GitCall[gitrpc.ReviewCommentReplyResult](t, gs, "review.comment.reply",
		gitrpc.ReviewCommentReplyParams{RepoID: tgt.GitRepoID, Branch: tgt.Branch, ID: id(2), Body: "Once is enough."})
	if c := gitReply.Comment; c.State != "open" || c.SentAt != nil || len(c.Replies) != 2 || c.Replies[1].Author != "user" {
		t.Fatalf("review.comment.reply = %+v, want the comment reopened with the owner's reply", c)
	}
}
