package adeflow_test

import (
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

type baseFx struct {
	app    *flowharness.App
	repo   *flowharness.Repo
	bare   *flowharness.Bare
	repoID string
}

// newBaseFx is an app with one imported clone "api" and an agent workflow "flow".
func newBaseFx(t *testing.T) *baseFx {
	t.Helper()
	app := flowharness.New(t)
	claude(app, map[string][]fakeagent.Action{"*": {{Name: "done"}}})
	repo, bare := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	return &baseFx{app: app, repo: repo, bare: bare, repoID: rec.ID}
}

// pushBranch creates name from main with one commit and pushes it, keeping the local copy.
func (f *baseFx) pushBranch(t *testing.T, name string) string {
	t.Helper()
	f.repo.Git("checkout", "-q", "-b", name, "main")
	sha := f.repo.Commit("work on "+name, map[string]string{strings.ReplaceAll(name, "/", "-") + ".txt": name + "\n"})
	f.repo.Git("push", "-q", "origin", name)
	f.repo.Checkout("main")
	return sha
}

func (f *baseFx) task(t *testing.T, title string, base adewire.BaseChoice) (adewire.Task, adewire.Branch) {
	t.Helper()
	args := adewire.CreateTaskArgs{Title: title, CodeRepoIDs: []string{f.repoID}}
	if base != (adewire.BaseChoice{}) {
		args.Bases = map[string]adewire.BaseChoice{f.repoID: base}
		if base.Ref == "develop" {
			f.app.Contract(t, "ade-base", "args:AdeTaskService.CreateTask.bases#develop", base)
		}
	}
	task, err := f.app.W.AdeTask.CreateTask(ctx, args)
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	return task, branchOf(t, board(t, f.app), task.ID, f.repoID)
}

func (f *baseFx) refresh(t *testing.T) {
	t.Helper()
	if _, err := f.app.W.AdeTask.Refresh(ctx, adewire.RefreshArgs{CodeRepoIDs: []string{f.repoID}}); err != nil {
		t.Fatal(err)
	}
}

func TestTaskBase(t *testing.T) {
	t.Run("picker lists remote-only branches and the planner branches", func(t *testing.T) {
		f := newBaseFx(t)
		f.pushBranch(t, "develop")
		f.repo.Git("branch", "-D", "develop")
		task, br := f.task(t, "Fix login", adewire.BaseChoice{})
		got, err := f.app.W.AdeTask.RepoBranches(ctx, adewire.RepoBranchesArgs{CodeRepoID: f.repoID, BranchID: br.ID})
		if err != nil {
			t.Fatal(err)
		}
		picks := map[string]adewire.BasePick{}
		for _, p := range got.Branches {
			picks[p.Name] = p
		}
		if got.MainName != "main" || !picks["develop"].Remote || picks["develop"].Local {
			t.Fatalf("picker = %+v, want main and remote-only develop", got)
		}
		// Contract ade-base: tests/ui/ade-v2-base-rebase.spec.ts "contract: ..." reads these.
		shown := got
		shown.Branches = []adewire.BasePick{picks["develop"]}
		f.app.Contract(t, "ade-base", "AdeTaskService.RepoBranches", shown)
		codes := map[string]string{}
		for _, p := range got.Branches {
			if p.BranchID != "" {
				codes[p.BranchID] = p.Excluded
			}
		}
		if codes[br.ID] != "self" {
			t.Fatalf("picker excluded %q for the branch of task %s, want self", codes[br.ID], task.ID)
		}
		_, child := f.task(t, "Stacked fix", adewire.BaseChoice{BranchID: br.ID})
		got, err = f.app.W.AdeTask.RepoBranches(ctx, adewire.RepoBranchesArgs{CodeRepoID: f.repoID, BranchID: br.ID})
		if err != nil {
			t.Fatal(err)
		}
		for _, p := range got.Branches {
			if p.BranchID == child.ID && p.Excluded != "stacked" {
				t.Fatalf("picker excluded %q for a branch stacked on it, want stacked", p.Excluded)
			}
		}
	})
}
