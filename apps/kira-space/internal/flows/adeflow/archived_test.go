package adeflow_test

import (
	"database/sql"
	"reflect"
	"slices"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"

	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/porcelain"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Contract ade-archived: tests/ui/ade-v2-archived.spec.ts reads these.

const archivedBranch = "feat/api-keep"

func TestArchivedTaskKeepsData(t *testing.T) {
	forge := fakehost.New()
	f := newTaskFixture(t, []fakeagent.Action{{Name: "done", Sh: rvImplement}},
		wireapp.WithGitHost(forge), wireapp.WithoutGh())
	app := f.app
	gitOut(t, f.repo.Dir, "remote", "set-url", "origin", "https://forge.test/acme/api.git")

	notes, est, hostURL := "<p>remember the cache</p>", "3h", "https://forge.test/acme/api/-/merge_requests/9"
	jira := &adewire.Jira{Key: "KIRA-12", URL: "https://jira.test/browse/KIRA-12"}
	if _, err := app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: f.taskID, Patch: adewire.TaskPatch{
		Est: &est, HostURL: &hostURL, Jira: jira,
	}}); err != nil {
		t.Fatalf("UpdateTask: %v", err)
	}
	if _, err := app.W.AdeTask.AddNote(ctx, adewire.AddNoteArgs{TaskID: f.taskID, Body: notes}); err != nil {
		t.Fatalf("AddNote: %v", err)
	}
	first := f.start(t, archivedBranch)
	waitSession(t, app, first.SessionID, "stopped")
	br := branchOf(t, board(t, app), f.taskID, f.repoID)
	before := taskOf(t, board(t, app), f.taskID)
	if before.HostLink == nil || before.Jira == nil {
		t.Fatalf("task before archive = %+v, want jira and host link", before)
	}

	// A review comment through the review window's git stream; opening the window pins the session.
	tgt := openReviewTarget(t, app, br.ID)
	gs := app.OpenGitStream()
	var opened gitrpc.RepoOpenResult
	gs.MustRequest("repo.open", gitrpc.RepoOpenParams{Path: filepath.Join(app.Work, "api")}, &opened)
	var added gitrpc.ReviewCommentAddResult
	gs.MustRequest("review.comment.add", gitrpc.ReviewCommentAddParams{
		RepoID: tgt.GitRepoID, Branch: tgt.Branch, Path: "r.txt", At: gitOut(t, br.Worktree, "rev-parse", "HEAD"),
		Range: lineRange(2), Body: "rename this", Kind: "change",
	}, &added)

	mark := app.Events.Mark()
	if err := app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: f.taskID}); err != nil {
		t.Fatalf("ArchiveTask: %v", err)
	}
	// The archive's board push tells windows to refetch History; the board itself carries none.
	app.Events.WaitAfter(t, mark, adewire.ChannelBoard, func(ev flowtest.Event) bool {
		var p adewire.BoardChangedEvent
		ev.Decode(t, &p)
		return p.History
	}, waitFor)
	hist := history(t, app)
	if len(hist) != 1 || hist[0].TaskID != f.taskID {
		t.Fatalf("history after archive = %+v, want the task", hist)
	}
	// Review sessions are keyed by repo and branch name: archive moves the comments onto the row.
	liveComments := func() int {
		var res struct {
			Comments []struct{ Body string } `json:"comments"`
		}
		stream := app.OpenGitStream()
		stream.MustRequest("repo.open", gitrpc.RepoOpenParams{Path: filepath.Join(app.Work, "api")}, &opened)
		stream.MustRequest("review.comment.list", gitrpc.ReviewCommentListParams{RepoID: tgt.GitRepoID, Branch: tgt.Branch}, &res)
		return len(res.Comments)
	}
	if n := liveComments(); n != 0 {
		t.Fatalf("live comments after archive = %d, want 0", n)
	}
	args := adewire.TaskArgs{TaskID: f.taskID}
	app.Contract(t, "ade-archived", "args:AdeTaskService.ArchivedTask", args)
	app.Contract(t, "ade-archived", "args:AdeTaskService.RestoreTask", args)

	got, err := app.W.AdeTask.ArchivedTask(ctx, args)
	if err != nil {
		t.Fatalf("ArchivedTask: %v", err)
	}
	wt := got.Task
	if wt.Notes != notes || wt.Est != est || wt.Jira == nil || wt.Jira.Key != jira.Key || wt.Jira.URL != jira.URL || wt.HostLink == nil || *wt.HostLink != *before.HostLink ||
		wt.Status != before.Status || wt.Title != before.Title {
		t.Fatalf("archived task = %+v, want the pre-archive notes, jira, link, estimate and waiting line of %+v", wt, before)
	}
	if len(got.Branches) != 1 {
		t.Fatalf("archived branches = %d, want 1", len(got.Branches))
	}
	if ab := got.Branches[0]; ab.Name != archivedBranch || ab.Removed || ab.CodeRepoID != f.repoID {
		t.Fatalf("archived branch = %+v, want the named, attached row of repo %s", ab, f.repoID)
	}
	app.Contract(t, "ade-archived", "AdeTaskService.ArchivedTask", got, flowtest.Mask(
		"id", "taskId", "branchId", "codeRepoId", "runId", "sessionId", "createdAt", "addedAt", "archivedAt", "startedAt", "finishedAt",
		"exitCode", "since", "color"))
	app.Contract(t, "ade-archived", "AdeTaskService.History", adewire.HistoryResult{History: hist}, flowtest.Mask("archivedAt"))

	restored, err := app.W.AdeTask.RestoreTask(ctx, args)
	if err != nil || restored.ID != f.taskID || len(restored.BranchIDs) != 1 {
		t.Fatalf("RestoreTask = %+v, %v", restored, err)
	}
	b, hist := board(t, app), history(t, app)
	if len(hist) != 0 || len(b.Plan.Order) != 1 || b.Plan.Order[0] != f.taskID || b.Plan.Day[f.taskID] != "" {
		t.Fatalf("board after restore: history %+v, plan %+v, want the task in Later", hist, b.Plan)
	}
	rb := branchOf(t, b, f.taskID, f.repoID)
	if rb.Name != archivedBranch || rb.Worktree != "" || rb.Setup != nil {
		t.Fatalf("restored branch = %+v, want the name, no worktree and no stale setup", rb)
	}
	if _, err := app.W.AdeTask.ArchivedTask(ctx, args); errCode(err) != "E_BAD_REQUEST" {
		t.Fatalf("ArchivedTask of a live task = %v, want E_BAD_REQUEST", err)
	}

	if n := liveComments(); n != 1 {
		t.Fatalf("live comments after restore = %d, want the 1 archived comment back", n)
	}

	// Refusal: the branch name is live on another task.
	if err := app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: args.TaskID}); err != nil {
		t.Fatalf("second archive: %v", err)
	}
	other := createTask(t, app, "Other", f.repoID)
	row := branchOf(t, board(t, app), other.ID, f.repoID)
	if _, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: row.ID, Name: archivedBranch, Existing: true}); err != nil {
		t.Fatalf("SetTaskBranch: %v", err)
	}
	// The other task reuses the name: it starts a fresh session.
	if n := liveComments(); n != 0 {
		t.Fatalf("live comments on the reused name = %d, want 0", n)
	}
	_, err = app.W.AdeTask.RestoreTask(ctx, args)
	if errCode(err) != "E_BAD_REQUEST" || !strings.Contains(err.Error(), archivedBranch) {
		t.Fatalf("RestoreTask over a live name = %v, want E_BAD_REQUEST naming %s", err, archivedBranch)
	}
	app.Contract(t, "ade-archived", "error:AdeTaskService.RestoreTask#branch-live", err.Error())
	if _, err := app.W.AdeTask.ArchivedTask(ctx, args); err != nil {
		t.Fatalf("task left the archive after a refused restore: %v", err)
	}
}

// Resume of an archived task's session: Restore brings the task back, Take over continues the
// conversation in a recreated worktree; contract ade-archived: tests/ui/ade-v2-archived.spec.ts.
func TestResumeArchivedSession(t *testing.T) {
	f := newTaskFixture(t, []fakeagent.Action{{Name: "done"}},
		wireapp.WithTrackerGrace(time.Second))
	app := f.app
	sess := f.start(t, archivedBranch)
	waitSession(t, app, sess.SessionID, "stopped")
	args := adewire.TaskArgs{TaskID: f.taskID}
	if err := app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: args.TaskID}); err != nil {
		t.Fatal(err)
	}
	if _, err := app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: sess.SessionID}); err == nil {
		t.Fatal("TakeOver of an archived task's session succeeded")
	}
	if _, err := app.W.AdeTask.RestoreTask(ctx, args); err != nil {
		t.Fatal(err)
	}
	takeArgs := adewire.TakeOverArgs{SessionID: sess.SessionID, StopIfRunning: true}
	app.Contract(t, "ade-archived", "args:AdeTaskService.TakeOver", takeArgs)
	var launch adewire.Launch
	testx.WaitUntil(t, waitFor, func() bool {
		l, err := app.W.AdeTask.TakeOver(ctx, takeArgs)
		launch = l
		return err == nil
	})
	app.Contract(t, "ade-archived", "AdeTaskService.TakeOver#archived-resume", launch, flowtest.Mask("sessionId", "terminalId", "cwd", "command"))
	br := branchOf(t, board(t, app), f.taskID, f.repoID)
	if br.Worktree == "" || launch.Cwd != br.Worktree || !strings.Contains(launch.Command, "--resume") {
		t.Fatalf("resume launch = %+v, want a --resume in the restored worktree %q", launch, br.Worktree)
	}
	if got := sessionByID(t, app, sess.SessionID); got.TaskID != f.taskID || got.Cwd != br.Worktree {
		t.Fatalf("session after restore = %+v, want task %s in %q", got, f.taskID, br.Worktree)
	}
}

// Archive and restore keep comment ids, replies and the sent stamp; a snapshot from before replies
// were a list restores its one reply.
func TestRestoreKeepsReviewThreads(t *testing.T) {
	f := newTaskFixture(t, []fakeagent.Action{{Name: "done"}})
	app := f.app
	f.run(t, archivedBranch)
	br := branchOf(t, board(t, app), f.taskID, f.repoID)
	writeIn(t, br.Worktree, "r.txt", "one\ntwo\nthree\n")
	gitOut(t, br.Worktree, "add", "r.txt")
	gitOut(t, br.Worktree, "commit", "-q", "-m", "implement")
	tgt := openReviewTarget(t, app, br.ID)
	gs := app.OpenGitStream()
	gs.MustRequest("repo.open", gitrpc.RepoOpenParams{Path: filepath.Join(app.Work, "api")}, &gitrpc.RepoOpenResult{})
	tip := gitOut(t, br.Worktree, "rev-parse", "HEAD")
	testx.WaitUntil(t, waitFor, func() bool {
		refs := wirestream.GitCall[gitsession.RefsResult](t, gs, "refs.list", gitrpc.RefsListParams{RepoID: tgt.GitRepoID})
		return slices.ContainsFunc(refs.Branches, func(b porcelain.RefRow) bool {
			return b.ShortName == tgt.Branch && b.ObjectID == tip
		})
	})
	for _, line := range []int{1, 2} {
		gs.MustRequest("review.comment.add", gitrpc.ReviewCommentAddParams{
			RepoID: tgt.GitRepoID, Branch: tgt.Branch, Path: "r.txt", At: tip, Range: lineRange(line), Body: "note",
		}, &gitrpc.ReviewCommentAddResult{})
	}
	if _, err := app.W.AdeTask.ForwardReviewComments(ctx, adewire.ForwardReviewArgs{BranchID: br.ID}); err != nil {
		t.Fatal(err)
	}
	list := func() []gitsession.CommentEntry {
		stream := app.OpenGitStream()
		stream.MustRequest("repo.open", gitrpc.RepoOpenParams{Path: filepath.Join(app.Work, "api")}, &gitrpc.RepoOpenResult{})
		return wirestream.GitCall[gitsession.CommentListResult](t, stream, "review.comment.list",
			gitrpc.ReviewCommentListParams{RepoID: tgt.GitRepoID, Branch: tgt.Branch}).Comments
	}
	second := list()[1].ID
	gs.MustRequest("review.comment.reply",
		gitrpc.ReviewCommentReplyParams{RepoID: tgt.GitRepoID, Branch: tgt.Branch, ID: second, Body: "still open"},
		&gitrpc.ReviewCommentReplyResult{})
	before := list()

	args := adewire.TaskArgs{TaskID: f.taskID}
	roundTrip := func(between func()) []gitsession.CommentEntry {
		t.Helper()
		if err := app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: f.taskID}); err != nil {
			t.Fatal(err)
		}
		if between != nil {
			between()
		}
		if _, err := app.W.AdeTask.RestoreTask(ctx, args); err != nil {
			t.Fatal(err)
		}
		return list()
	}
	after := roundTrip(nil)
	if !reflect.DeepEqual(after, before) || before[0].SentAt == nil || before[1].SentAt != nil || len(before[1].Replies) != 1 {
		t.Fatalf("comments after restore = %+v, want %+v", after, before)
	}

	old := roundTrip(func() {
		got, err := app.W.AdeTask.ArchivedTask(ctx, args)
		if err != nil {
			t.Fatal(err)
		}
		snapshot := `[{"path":"r.txt","start":1,"end":1,"body":"old","anchorSha":"` + tip + `","anchorBlobOid":"x",` +
			`"kind":"change","state":"addressed","reply":"done that","createdAt":1,"repliedAt":2,"sentAt":1}]`
		app.RestartAfter(func(db *sql.DB) {
			if _, err := db.Exec(`UPDATE ade_task_branches SET review_comments = ? WHERE id = ?`, snapshot, got.Branches[0].ID); err != nil {
				t.Fatal(err)
			}
		})
	})
	if len(old) != 1 || old[0].ID == "" || old[0].State != "addressed" || old[0].SentAt == nil ||
		len(old[0].Replies) != 1 || old[0].Replies[0].Author != "agent" || old[0].Replies[0].Body != "done that" {
		t.Fatalf("comments from an old snapshot = %+v", old)
	}
}
