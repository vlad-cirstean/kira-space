package ade

import (
	"context"
	"slices"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/scriptruns"
)

// RequiredServices reads the repo services the task needs and whether a Kira run of each is live;
// read only. A script that runs in its own folder is listed once.
func (b *TaskBoard) RequiredServices(ctx context.Context, taskID string) (adewire.RequiredServices, error) {
	out := adewire.RequiredServices{Items: []adewire.RequiredService{}}
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return out, err
	}
	items, err := b.declaredServices(ctx, tc, b.newAttachCache())
	seen := map[string]bool{}
	for _, item := range items {
		if item.BranchID == "" && item.ScriptID != "" {
			if seen[item.ScriptID] {
				continue
			}
			seen[item.ScriptID] = true
		}
		out.Items = append(out.Items, item)
	}
	return out, err
}

// declaredServices lists each repo's declared services in settings order. A script that runs in its
// own folder comes once per repo that declares it.
func (b *TaskBoard) declaredServices(ctx context.Context, tc *taskCtx, cache *attachCache) ([]adewire.RequiredService, error) {
	if b.deps.RepoServices == nil || b.deps.CodeRepos == nil {
		return nil, nil
	}
	todo, err := b.repoServiceRefs(tc)
	if err != nil || len(todo) == 0 {
		return nil, err
	}
	all, err := b.listScripts()
	if err != nil {
		return nil, err
	}
	var out []adewire.RequiredService
	seen := map[string]bool{}
	for _, r := range todo {
		for _, ref := range r.refs {
			item := adewire.RequiredService{CodeRepoID: r.id, Script: ref.Script, Params: ref.Values()}
			script, err := findRefScript(all, repoFileUse, ref.Script)
			if err != nil {
				item.State, item.Problem = adewire.ServiceInvalid, err.Error()
				out = append(out, item)
				continue
			}
			item.ScriptID = script.ID
			if !script.UseAdeDir {
				if seen[r.id+"/"+script.ID] {
					continue
				}
				seen[r.id+"/"+script.ID] = true
				run, err := b.runningScript(script.ID)
				if err != nil {
					return out, err
				}
				item.State, item.RunID = serviceState(run)
				out = append(out, item)
				continue
			}
			per, err := b.branchServices(ctx, tc, tc.task.ID, item, script.ID, cache, seen)
			if err != nil {
				return out, err
			}
			out = append(out, per...)
		}
	}
	return out, nil
}

type repoRefs struct {
	id   string
	refs []model.ScriptRef
}

// repoServiceRefs lists, per repo of the task's branches, the services its settings declare.
func (b *TaskBoard) repoServiceRefs(tc *taskCtx) ([]repoRefs, error) {
	var repoIDs []string
	for _, br := range tc.branches {
		if !slices.Contains(repoIDs, br.CodeRepoID) {
			repoIDs = append(repoIDs, br.CodeRepoID)
		}
	}
	var todo []repoRefs
	for _, id := range repoIDs {
		rec, err := b.deps.CodeRepos.Get(id)
		if err != nil {
			return nil, err
		}
		if rec == nil {
			continue
		}
		if refs := b.deps.RepoServices(rec.RepoID); len(refs) > 0 {
			todo = append(todo, repoRefs{id, refs})
		}
	}
	return todo, nil
}

// branchServices adds one entry per mine branch of the item's repo for a service that runs in the
// ADE worktree.
func (b *TaskBoard) branchServices(ctx context.Context, tc *taskCtx, taskID string, item adewire.RequiredService, scriptID string, cache *attachCache, seen map[string]bool) ([]adewire.RequiredService, error) {
	var out []adewire.RequiredService
	for _, sb := range tc.branches {
		if sb.CodeRepoID != item.CodeRepoID || sb.Kind != model.AdeBranchKindMine || seen[scriptID+"/"+sb.ID] {
			continue
		}
		seen[scriptID+"/"+sb.ID] = true
		per := item
		per.BranchID = sb.ID
		at, err := cache.worktree(ctx, sb)
		if err != nil {
			per.State, per.Problem = adewire.ServiceInvalid, err.Error()
			out = append(out, per)
			continue
		}
		if at.attached == "" {
			per.State = adewire.ServiceNoWorktree
		} else {
			var run *scriptruns.Run
			if b.deps.ScriptRuns != nil {
				if run, err = b.deps.ScriptRuns.Running(scriptID, taskID, sb.ID); err != nil {
					per.State, per.Problem = adewire.ServiceInvalid, err.Error()
					out = append(out, per)
					continue
				}
			}
			per.State, per.RunID = serviceState(run)
		}
		out = append(out, per)
	}
	return out, nil
}

func (b *TaskBoard) runningScript(scriptID string) (*scriptruns.Run, error) {
	if b.deps.ScriptRuns == nil {
		return nil, nil
	}
	return b.deps.ScriptRuns.RunningScript(scriptID)
}

func serviceState(run *scriptruns.Run) (state, runID string) {
	if run == nil {
		return adewire.ServiceStopped, ""
	}
	return adewire.ServiceRunning, run.ID
}
