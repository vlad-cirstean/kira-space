package adeflow_test

import (
	"path/filepath"
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitsession"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const reviewSyncContract = "ade-review-sync"

func reviewFilePaths(res gitsession.RangeFilesResult) []string {
	paths := make([]string, 0, len(res.Files))
	for _, e := range res.Files {
		paths = append(paths, e.Change.Path)
	}
	slices.Sort(paths)
	return paths
}

// Backend half of ade-review-sync: trailing branch and base are reported, Fetch updates remotes,
// Update fast-forwards only strictly-behind refs.
func TestReviewSync(t *testing.T) {
	f, br := doneFixture(t, "feat/api-sync")
	app, wt := f.app, br.Worktree
	maskSync := []flowtest.ContractOption{flowtest.Mask("lastFetchAt"), flowtest.Replace(wt, "<worktree>")}

	commitIn(t, wt, "mine.txt")
	gitOut(t, wt, "push", "-q", "-u", "origin", "feat/api-sync")
	mainBase := gitOut(t, wt, "rev-parse", "origin/main")

	mate := f.bare.Clone(filepath.Join(app.Work, "mate"))
	mate.Git("checkout", "-q", "-b", "feat/api-sync", "origin/feat/api-sync")
	mate.Commit("teammate", map[string]string{"teammate.txt": "t\n"})
	mate.Git("push", "-q", "origin", "feat/api-sync")
	mate.Checkout("main")
	mate.Commit("main moved", map[string]string{"main-new.txt": "m\n"})
	mate.Git("push", "-q", "origin", "main")

	tgt := openReviewTarget(t, app, br.ID)
	gs := app.OpenGitStream()
	var opened gitrpc.RepoOpenResult
	gs.MustRequest("repo.open", gitrpc.RepoOpenParams{Path: filepath.Join(app.Work, "api")}, &opened)
	filesParams := gitrpc.ReviewFilesParams{RepoID: tgt.GitRepoID, Branch: tgt.Branch, Base: tgt.Base}
	listFiles := func() gitsession.RangeFilesResult {
		t.Helper()
		var res gitsession.RangeFilesResult
		gs.MustRequest("review.files", filesParams, &res)
		return res
	}
	args := adewire.BranchArgs{BranchID: br.ID}
	app.Contract(t, reviewSyncContract, "args:AdeTaskService.ReviewSync", args)

	before, err := app.W.AdeTask.ReviewSync(ctx, args)
	if err != nil {
		t.Fatal(err)
	}
	if before.Remote != "origin" || before.Base.State != "remote" || before.Base.Name != "origin/main" ||
		before.Branch.State != "current" || before.Branch.Worktree != wt {
		t.Fatalf("sync before fetch = %+v, want a remote base and a current branch checked out in %s", before, wt)
	}
	app.Contract(t, reviewSyncContract, "AdeTaskService.ReviewSync#before", before, maskSync...)
	// The commit above is an out-of-band git write: the shared refs cache drops only when the
	// watcher's debounced signal lands.
	var got []string
	testx.WaitUntil(t, waitFor, func() bool {
		got = reviewFilePaths(listFiles())
		return slices.Equal(got, []string{"mine.txt"})
	})

	if res, err := app.W.AdeTask.ReviewFetch(ctx, args); err != nil || res.Error != nil {
		t.Fatalf("ReviewFetch = %+v, %v", res, err)
	}
	afterFetch, err := app.W.AdeTask.ReviewSync(ctx, args)
	if err != nil {
		t.Fatal(err)
	}
	if afterFetch.LastFetchAt == nil || afterFetch.Branch.State != "behind" || afterFetch.Branch.Behind != 1 || afterFetch.Branch.Ahead != 0 {
		t.Fatalf("sync after fetch = %+v, want the branch 1 behind", afterFetch)
	}
	app.Contract(t, reviewSyncContract, "AdeTaskService.ReviewSync#afterFetch", afterFetch, maskSync...)
	// Three dot: the moved base changes the base tip, not the merge base or list.
	res := listFiles()
	if res.MergeBase != mainBase || !slices.Equal(reviewFilePaths(res), []string{"mine.txt"}) {
		t.Fatalf("after fetch merge base %s files %v, want %s and mine.txt", res.MergeBase, reviewFilePaths(res), mainBase)
	}

	updateArgs := adewire.ReviewUpdateLocalArgs{BranchID: br.ID, Side: "branch"}
	app.Contract(t, reviewSyncContract, "args:AdeTaskService.ReviewUpdateLocal", updateArgs)
	afterUpdate, err := app.W.AdeTask.ReviewUpdateLocal(ctx, updateArgs)
	if err != nil {
		t.Fatal(err)
	}
	if afterUpdate.Branch.State != "current" || gitOut(t, wt, "rev-parse", "HEAD") != gitOut(t, wt, "rev-parse", "origin/feat/api-sync") {
		t.Fatalf("sync after update = %+v, want the worktree at origin/feat/api-sync", afterUpdate)
	}
	app.Contract(t, reviewSyncContract, "AdeTaskService.ReviewUpdateLocal#afterUpdate", afterUpdate, maskSync...)
	if got := reviewFilePaths(listFiles()); !slices.Equal(got, []string{"mine.txt", "teammate.txt"}) {
		t.Fatalf("files after update = %v, want mine.txt and teammate.txt", got)
	}

	// A remote spelling is never written.
	if _, err := app.W.AdeTask.ReviewUpdateLocal(ctx, adewire.ReviewUpdateLocalArgs{BranchID: br.ID, Side: "base"}); errCode(err) != "E_BAD_REQUEST" {
		t.Fatalf("update of a remote base = %v, want E_BAD_REQUEST", err)
	}
	if _, err := app.W.AdeTask.ReviewUpdateLocal(ctx, adewire.ReviewUpdateLocalArgs{BranchID: br.ID, Side: "other"}); err == nil {
		t.Fatal("update accepted an unknown side")
	}

	// Diverged: a local and a remote commit. Neither ref moves.
	commitIn(t, wt, "local.txt")
	mate.Checkout("feat/api-sync")
	mate.Commit("teammate again", map[string]string{"teammate2.txt": "t2\n"})
	mate.Git("push", "-q", "origin", "feat/api-sync")
	if res, err := app.W.AdeTask.ReviewFetch(ctx, args); err != nil || res.Error != nil {
		t.Fatalf("ReviewFetch = %+v, %v", res, err)
	}
	diverged, err := app.W.AdeTask.ReviewSync(ctx, args)
	if err != nil || diverged.Branch.State != "diverged" || diverged.Branch.Ahead != 1 || diverged.Branch.Behind != 1 {
		t.Fatalf("sync = %+v, %v, want a diverged branch", diverged, err)
	}
	app.Contract(t, reviewSyncContract, "AdeTaskService.ReviewSync#diverged", diverged, maskSync...)
	local, remote := gitOut(t, wt, "rev-parse", "HEAD"), gitOut(t, wt, "rev-parse", "origin/feat/api-sync")
	if _, err := app.W.AdeTask.ReviewUpdateLocal(ctx, updateArgs); errCode(err) != "E_BAD_REQUEST" {
		t.Fatalf("update of a diverged branch = %v, want E_BAD_REQUEST", err)
	}
	if gitOut(t, wt, "rev-parse", "HEAD") != local || gitOut(t, wt, "rev-parse", "origin/feat/api-sync") != remote {
		t.Fatal("a refused update moved a ref")
	}

	// An unreachable remote reports its error and changes nothing.
	f.repo.Git("remote", "set-url", "origin", "file://"+filepath.Join(app.Work, "no-such-remote.git"))
	failed, err := app.W.AdeTask.ReviewFetch(ctx, args)
	if err != nil || failed.Error == nil {
		t.Fatalf("fetch from a missing remote = %+v, %v, want an error", failed, err)
	}
	app.Contract(t, reviewSyncContract, "AdeTaskService.ReviewFetch#fetchError", failed, maskSync...)
}
