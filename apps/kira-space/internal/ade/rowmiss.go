package ade

import (
	"context"
	"errors"
	"maps"
	"slices"

	"github.com/kirathecat/kira-studio/internal/agentmcp"
)

// rowMiss is a lookup that found no task row; the agent reads text. A caller retries it once
// after a synchronous reconcile (reconcileOnMiss).
type rowMiss struct{ text string }

func (e rowMiss) Error() string { return e.text }
func (e rowMiss) Unwrap() error { return agentmcp.ToolError(e.text) }

// missHint names what the call pointed at: a repo reference and a folder, either may be empty.
type missHint struct{ repo, dir string }

// reconcileOnMiss runs try; on a rowMiss it reconciles the caller's repos once, synchronously, and
// runs try again. The caller holds no task lock.
func (b *TaskBoard) reconcileOnMiss(ctx context.Context, call agentmcp.SpaceCall, h missHint, try func() error) error {
	err := try()
	var miss rowMiss
	if !errors.As(err, &miss) {
		return err
	}
	b.flushRepos(ctx, call, h)
	return try()
}

// flushRepos reconciles the repos the call may mean: the session's and the task's, the named repo
// and the repo of the named folder.
func (b *TaskBoard) flushRepos(ctx context.Context, call agentmcp.SpaceCall, h missHint) {
	ids := b.sessionRepoSet(call.SessionID, call.TaskID)
	if h.repo != "" {
		if cands, _, err := b.registeredCandidates(); err == nil {
			if id, err := resolveRepoRef(h.repo, cands, "registered"); err == nil {
				ids[id] = true
			}
		}
	}
	if h.dir != "" {
		if repo, ok := b.repoOfDirHook(ctx, h.dir); ok {
			ids[repo.ID] = true
		}
	}
	for _, id := range slices.Sorted(maps.Keys(ids)) {
		rec, err := b.deps.CodeRepos.Get(id)
		if err != nil || rec == nil {
			continue
		}
		// watch asks for no change request refresh, so a lookup never waits on the host.
		b.reconcileRepo(ctx, *rec, reconCause{trigger: "watch"})
	}
}
