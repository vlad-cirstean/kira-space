package mobileflow_test

import (
	"net/http"
	"path/filepath"
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/porcelain"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// The phone lists a task's review threads, resolves, reopens, replies and sends them; contract
// ade-review-threads: tests/mobile/review-threads.spec.ts.
func TestPhoneReviewThreads(t *testing.T) {
	f := newFixture(t)
	app := f.app
	wt := rig.NewRepo(t, f.branch.Worktree)
	tip := wt.Commit("implement", map[string]string{"r.txt": "one\ntwo\nthree\n"})

	if _, err := app.W.AdeTask.OpenReviewWindow(ctx, bridge.OpenReviewWindowArgs{BranchID: f.branch.ID}); err != nil {
		t.Fatal(err)
	}
	opened := app.WindowMgr.Opened
	target, err := app.W.AdeTask.ReviewWindowTarget(ctx, adewire.WindowKeyArgs{WindowKey: opened[len(opened)-1].Key})
	if err != nil || target == nil {
		t.Fatalf("ReviewWindowTarget = %+v, %v", target, err)
	}
	gs := app.OpenGitStream()
	gs.MustRequest("repo.open", gitrpc.RepoOpenParams{Path: filepath.Join(app.Work, "api")}, &gitrpc.RepoOpenResult{})
	testx.WaitUntil(t, waitFor, func() bool {
		refs := wirestream.GitCall[gitsession.RefsResult](t, gs, "refs.list", gitrpc.RefsListParams{RepoID: target.GitRepoID})
		return slices.ContainsFunc(refs.Branches, func(b porcelain.RefRow) bool {
			return b.ShortName == target.Branch && b.ObjectID == tip
		})
	})
	added := wirestream.GitCall[gitrpc.ReviewCommentAddResult](t, gs, "review.comment.add", gitrpc.ReviewCommentAddParams{
		RepoID: target.GitRepoID, Branch: target.Branch, Path: "r.txt", At: tip,
		Range: gitreview.LineRange{Start: 2, End: 2}, Body: "why twice?", Kind: "question",
	}).Comment

	p, deviceID := pairedPhone(t, f)
	if err := app.W.Mobile.SetDevicePermissions(bridge.MobileDevicePermissionsArgs{ID: deviceID, Write: true, AgentInput: true}); err != nil {
		t.Fatal(err)
	}
	stream := p.events()
	mask := flowtest.Mask("at", "createdAt", "anchorSha", "sentAt", "gitRepoId", "branchId", "id")

	read := func() adewire.ReviewBranchComments {
		t.Helper()
		r := p.get("/api/ade/tasks/review-comments?taskId=" + f.task.ID)
		var out adewire.TaskReviewComments
		r.json(t, &out)
		if r.Status != http.StatusOK || len(out.Branches) != 1 || len(out.Branches[0].Comments) != 1 {
			t.Fatalf("review comments = %d %s", r.Status, r.Body)
		}
		return out.Branches[0]
	}
	post := func(path string, body map[string]string) reply {
		t.Helper()
		r := p.post(path, body)
		if r.Status != http.StatusOK {
			t.Fatalf("%s = %d %s", path, r.Status, r.Body)
		}
		return r
	}
	app.Contract(t, "ade-review-threads", "http:GET /api/ade/tasks/review-comments", p.get("/api/ade/tasks/review-comments?taskId="+f.task.ID).raw(t), mask)
	if got := read(); got.BranchID != f.branch.ID || got.Unsent != 1 {
		t.Fatalf("first read = %+v", got)
	}

	ref := map[string]string{"branchId": f.branch.ID, "id": added.ID}
	post("/api/ade/review-comments/state", map[string]string{"branchId": f.branch.ID, "id": added.ID, "state": "addressed"})
	stream.wait(t, adewire.ChannelReview, waitFor)
	if got := read(); got.Unsent != 0 || got.Comments[0].State != "addressed" {
		t.Fatalf("after resolve = %+v", got)
	}

	ref["text"] = "the retry path too"
	replied := post("/api/ade/review-comments/reply", ref)
	app.Contract(t, "ade-review-threads", "http:POST /api/ade/review-comments/reply", replied.raw(t), mask)
	got := read()
	if c := got.Comments[0]; got.Unsent != 1 || c.State != "open" || len(c.Replies) != 1 || c.Replies[0].Author != gitreview.AuthorUser {
		t.Fatalf("after reply = %+v", got)
	}

	body := map[string]string{"branchId": f.branch.ID}
	if r := p.post("/api/ade/review-comments/send", body); r.Status != http.StatusForbidden || r.code(t) != "E_AGENT_INPUT_OFF/global" {
		t.Fatalf("send without agent input = %d %s", r.Status, r.Body)
	}
	if _, err := app.W.Mobile.SetAgentInputEnabled(bridge.MobileSetAgentInputArgs{Enabled: true}); err != nil {
		t.Fatal(err)
	}
	sent := post("/api/ade/review-comments/send", body)
	app.Contract(t, "ade-review-threads", "http:POST /api/ade/review-comments/send", sent.raw(t))
	if got := read(); got.Unsent != 0 || got.Comments[0].SentAt == nil {
		t.Fatalf("after send = %+v", got)
	}
}
