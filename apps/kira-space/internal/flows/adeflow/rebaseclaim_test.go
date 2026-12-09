package adeflow_test

import (
	"strings"
	"sync"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// A stacked child sits in the parent's rebase stack and is a root of its own: started from both
// ends at once, only one rebase claims the child's branch.
func TestRebaseClaimsStackOnce(t *testing.T) {
	f, _, br := newRbFx(t)
	child, err := f.app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{
		Title: "child", CodeRepoIDs: []string{f.repoID}, WorkflowID: "flow",
		Bases: map[string]adewire.BaseChoice{f.repoID: {BranchID: br.ID}},
	})
	if err != nil {
		t.Fatal(err)
	}
	cb := f.branch(t, child.ID)
	claude(f.app, map[string][]fakeagent.Action{"*": {{Name: "done", Sh: "git commit -q --allow-empty -m child"}}})
	if _, err := f.app.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: child.ID, BranchNames: map[string]string{cb.ID: "feat/child"}}); err != nil {
		t.Fatal(err)
	}
	waitRun(t, f.app, child.ID, "one", "done")
	cb = f.branch(t, child.ID)

	// The parent moves on, so the child is behind it and its own rebase has work. Moving the child
	// onto main would take it out of the parent's stack, which is a different scenario.
	tip := strings.TrimSpace(gitIn(t, f.repo.Dir, "commit-tree", "-p", "feat/a", "-m", "parent moves", "feat/a^{tree}"))
	gitIn(t, f.repo.Dir, "update-ref", "refs/heads/feat/a", tip)
	gitIn(t, f.repo.Dir, "push", "-q", "origin", "feat/a")
	testx.WaitUntil(t, waitFor, func() bool {
		pv, err := f.app.W.AdeTask.RebasePreview(ctx, adewire.OntoArgs{BranchID: cb.ID})
		return err == nil && !pv.NoOp
	})
	claude(f.app, map[string][]fakeagent.Action{"*": {{Name: "sleep"}}})
	starts := make([]adewire.RebaseStart, 2)
	errs := make([]error, 2)
	var wg sync.WaitGroup
	for i, args := range []adewire.RebaseArgs{{BranchID: br.ID}, {BranchID: cb.ID}} {
		wg.Add(1)
		go func() {
			defer wg.Done()
			starts[i], errs[i] = f.app.W.AdeTask.Rebase(ctx, args)
		}()
	}
	wg.Wait()
	for i, start := range starts {
		if errs[i] == nil && start.RunID != "" {
			t.Cleanup(func() { _ = f.app.W.AdeTask.StopRun(ctx, adewire.RunArgs{RunID: start.RunID}) })
		}
	}
	if (errs[0] == nil) == (errs[1] == nil) {
		t.Fatalf("rebases of the same stack = %v %+v and %v %+v, want exactly one started", errs[0], starts[0], errs[1], starts[1])
	}
	for _, err := range errs {
		if err != nil && !strings.Contains(err.Error(), "already running") {
			t.Fatalf("refusal = %v, want 'a rebase is already running'", err)
		}
	}
}
