package journeyflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/githost"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// One task on two repos goes from idea to merged and archived with one failure injected per
// stage.
func TestADETaskEveryFailure(t *testing.T) {
	forge := fakehost.New()
	app := wireapp.New(t, wireapp.WithGitHost(forge), wireapp.WithoutGh(), wireapp.WithTrackerGrace(time.Second))
	apiRepo, apiBare := cloneWithMain(app, filepath.Join(app.Work, "api"))
	webRepo, webBare := cloneWithMain(app, filepath.Join(app.Work, "web"))
	api, web := importRepo(t, app, apiRepo.Dir), importRepo(t, app, webRepo.Dir)
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Ship it", CodeRepoIDs: []string{api.ID, web.ID}})
	if err != nil {
		t.Fatal(err)
	}
	named := func(repoID, name, file string) adewire.Branch {
		t.Helper()
		br, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: branchOf(t, board(t, app), task.ID, repoID).ID, Name: name})
		if err != nil {
			t.Fatalf("SetTaskBranch %s: %v", name, err)
		}
		if err := os.WriteFile(filepath.Join(br.Worktree, file), []byte(file+"\n"), 0o644); err != nil {
			t.Fatal(err)
		}
		gitOut(t, app, br.Worktree, "add", "-A")
		gitOut(t, app, br.Worktree, "commit", "-q", "-m", file)
		return br
	}
	named(api.ID, "feat/api-j", "api.txt")
	named(web.ID, "feat/web-j", "web.txt")

	// 1. A restart loses nothing: branches, commits and worktrees stay.
	app.Restart()
	apiBr, webBr := branchOf(t, board(t, app), task.ID, api.ID), branchOf(t, board(t, app), task.ID, web.ID)
	for i, br := range []adewire.Branch{apiBr, webBr} {
		file := []string{"api.txt", "web.txt"}[i]
		if !exists(br.Worktree) || gitOut(t, app, br.Worktree, "log", "-1", "--format=%s") != file {
			t.Fatalf("after restart %s: worktree %s, want present with its commit", br.Name, br.Worktree)
		}
	}

	// 2. Publish from the terminal first; a branch tracking main refuses a force push.
	gitOut(t, app, webBr.Worktree, "push", "-q", "-u", "origin", "feat/web-j")
	gitOut(t, app, webBr.Worktree, "commit", "-q", "--amend", "-m", "web amended")
	mate := filepath.Join(app.Work, "web-mate")
	gitOut(t, app, app.Work, "clone", "-q", webBare.Dir, mate)
	gitOut(t, app, mate, "checkout", "-q", "feat/web-j")
	if err := os.WriteFile(filepath.Join(mate, "mate.txt"), []byte("mate\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	gitOut(t, app, mate, "add", "-A")
	gitOut(t, app, mate, "commit", "-q", "-m", "mate")
	gitOut(t, app, mate, "push", "-q", "origin", "feat/web-j")
	mateTip := gitOut(t, app, mate, "rev-parse", "HEAD")
	res, err := app.W.AdeTask.ForcePush(ctx, adewire.BranchArgs{BranchID: webBr.ID})
	if err != nil || res.Error == nil {
		t.Fatalf("ForcePush over a moved remote = %+v, %v, want a refusal", res, err)
	}
	if got := webBare.Git("rev-parse", "feat/web-j"); got != mateTip {
		t.Fatalf("remote web branch = %s, want the teammate's %s", got, mateTip)
	}
	gitOut(t, app, webBr.Worktree, "fetch", "-q", "origin")
	gitOut(t, app, webBr.Worktree, "rebase", "-q", "origin/feat/web-j")
	if res, err := app.W.AdeTask.ForcePush(ctx, adewire.BranchArgs{BranchID: webBr.ID}); err != nil || res.Error != nil {
		t.Fatalf("ForcePush after integrating = %+v %+v, %v", res, res.Error, err)
	}
	webTip := gitOut(t, app, webBr.Worktree, "rev-parse", "HEAD")
	if got := webBare.Git("rev-parse", "feat/web-j"); got != webTip {
		t.Fatalf("remote web branch = %s, want the pushed %s", got, webTip)
	}
	gitOut(t, app, webBr.Worktree, "push", "-q", "origin", "HEAD:main")

	// 3. A clashing change on main fails api's rebase; abort restores the tip, a second try
	// resolves it.
	apiRepo.Checkout("main")
	apiRepo.Commit("main api", map[string]string{"api.txt": "from main\n"})
	apiRepo.Git("push", "-q", "origin", "main")
	before := gitOut(t, app, apiBr.Worktree, "rev-parse", "HEAD")
	testx.WaitUntil(t, waitFor, func() bool {
		pv, err := app.W.AdeTask.RebasePreview(ctx, adewire.OntoArgs{BranchID: apiBr.ID})
		return err == nil && !pv.NoOp
	})
	ask, err := app.W.AdeTask.AskOrchestrator(ctx, adewire.AskArgs{BranchID: apiBr.ID, Request: adewire.RequestRebase})
	if err != nil || ask.Delivered || ask.NoOp {
		t.Fatalf("AskOrchestrator = %+v, %v, want a request queued for the absent orchestrator", ask, err)
	}
	// The orchestrator works the worktree with its own tools: a conflicting rebase, an abort, then
	// a resolved one.
	rebase := gitCmd(app, apiBr.Worktree, "rebase", "origin/main")
	if out, err := rebase.CombinedOutput(); err == nil {
		t.Fatalf("rebase onto the clashing main succeeded:\n%s", out)
	}
	inProgress := func() bool {
		for _, br := range board(t, app).Branches {
			if br.ID == apiBr.ID {
				return br.RebaseInProgress
			}
		}
		return false
	}
	testx.WaitUntil(t, waitFor, inProgress)
	abort := gitCmd(app, apiBr.Worktree, "rebase", "--abort")
	if out, err := abort.CombinedOutput(); err != nil {
		t.Fatalf("git rebase --abort: %v\n%s", err, out)
	}
	testx.WaitUntil(t, waitFor, func() bool { return !inProgress() })
	if got := gitOut(t, app, apiBr.Worktree, "rev-parse", "HEAD"); got != before {
		t.Fatalf("api tip after abort = %s, want %s", got, before)
	}
	gitOut(t, app, apiBr.Worktree, "merge", "-q", "-s", "ours", "origin/main", "-m", "resolve")
	gitOut(t, app, apiBr.Worktree, "push", "-q", "origin", "HEAD:main")
	gitOut(t, app, apiBr.Worktree, "push", "-q", "origin", "HEAD:refs/heads/feat/api-j")

	// 4. Rate limited host: change request reads never error, the board stays usable, the request
	// shows once it lifts.
	apiRepo.Git("remote", "set-url", "origin", "https://forge.test/acme/api.git")
	forge.AddChangeRequest(githost.ChangeRequest{Number: 3, Title: "Ship it", State: "open", HeadRef: "feat/api-j", HeadOwner: "acme", BaseRef: "main", URL: "https://forge.test/acme/api/-/merge_requests/3"})
	forge.SetRateLimited(time.Now().Add(time.Hour))
	if _, err := app.W.AdeTask.ChangeRequests(ctx); err != nil {
		t.Fatalf("limited ChangeRequests = %v, want a soft answer, not an error", err)
	}
	if taskOf(t, board(t, app), task.ID).ID == "" {
		t.Fatal("board lost the task while the host was limited")
	}
	forge.SetRateLimited(time.Time{})
	testx.WaitUntil(t, waitFor, func() bool {
		prs, err := app.W.AdeTask.ChangeRequests(ctx)
		return err == nil && prs.Branches[apiBr.ID].Number == 3
	})

	for name, w := range map[string]struct {
		bare *rig.Bare
		tip  string
	}{"api": {apiBare, gitOut(t, app, apiBr.Worktree, "rev-parse", "HEAD")}, "web": {webBare, webTip}} {
		if out := w.bare.Git("merge-base", "--is-ancestor", w.tip, "main"); strings.Contains(out, "fatal") {
			t.Fatalf("%s: tip %s not on the remote main: %s", name, w.tip, out)
		}
	}

	// Archive: worktrees go, the task moves to history.
	if err := app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: task.ID}); err != nil {
		t.Fatalf("ArchiveTask: %v", err)
	}
	for _, br := range []adewire.Branch{apiBr, webBr} {
		if exists(br.Worktree) {
			t.Fatalf("worktree %s survived the archive", br.Worktree)
		}
	}
	if hist := archivedHistory(t, app); len(hist) != 1 || hist[0].TaskID != task.ID {
		t.Fatalf("history = %+v, want the archived task", hist)
	}
	sessions, err := app.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	for _, s := range sessions.Sessions {
		if s.State == "running" {
			t.Fatalf("session %+v still running after the archive", s)
		}
	}
}
