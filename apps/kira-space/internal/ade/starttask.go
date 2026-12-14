package ade

import (
	"context"
	"errors"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// StartTask opens the task's orchestrator with no first message and no branch required. It works
// in the first row's worktree when a row has one, else in the first row's repo main checkout (the
// starting repo), else in a neutral task folder. Only the worktree case binds the session to a row:
// a row without a worktree later gets its own, and a bound orchestrator would block that row.
func (b *TaskBoard) StartTask(ctx context.Context, args adewire.StartTaskArgs) (adewire.Launch, error) {
	tr, err := b.tracker()
	if err != nil {
		return adewire.Launch{}, err
	}
	mu := b.taskMu(args.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.loadTaskCtx(args.TaskID)
	if err != nil {
		return adewire.Launch{}, err
	}
	if tc.task.Kind == model.AdeTaskKindReview {
		return adewire.Launch{}, invalid("a review task has no orchestrator")
	}
	if err := b.checkNotArchiving(tc.task.ID); err != nil {
		return adewire.Launch{}, err
	}
	if err := b.checkSingleOrchestrator(tr, tc, tc.task.ID); err != nil {
		return adewire.Launch{}, err
	}
	provider := func(*taskCtx) string { return args.Provider }
	noMessage := func(*taskCtx, model.AdeTaskBranch, string) string { return "" }
	cache := b.newAttachCache()
	for _, sb := range tc.branches {
		if sb.Name == "" {
			continue
		}
		if path, err := b.worktreeIn(ctx, cache, sb); err != nil {
			return adewire.Launch{}, err
		} else if path != "" {
			// Spawned agents may hold the row; checkSingleOrchestrator already refuses a second
			// orchestrator.
			return b.launchOnBranchLocked(ctx, tr, tc, sb, opStart, provider, noMessage)
		}
	}
	cwd, err := b.startCwd(ctx, tc)
	if err != nil {
		return adewire.Launch{}, err
	}
	launch, err := b.prepareWithGrant(ctx, tr, tc, PrepareArgs{TaskID: tc.task.ID, Cwd: cwd, Provider: args.Provider}, opStart, nil)
	if err == nil {
		b.resetRestarts(tc.task.ID)
	}
	return launch, err
}

// hostTaskFolder is a host task's folder in its host, made to exist (the store creates it).
func (b *TaskBoard) hostTaskFolder(ctx context.Context, host, taskID string) (string, error) {
	if _, err := b.hostStore(ctx, host, taskID); err != nil {
		return "", err
	}
	return b.filesDir(taskID)
}

// startCwd is where a task with no worktree starts: the first row's repo main checkout, else the
// neutral task folder. A host task's repo is not in the host before a branch is seeded, so it
// takes the host's task folder.
func (b *TaskBoard) startCwd(ctx context.Context, tc *taskCtx) (string, error) {
	host, err := b.hostOfTask(tc.task.ID)
	if err != nil {
		return "", err
	}
	if host != "" {
		return b.hostTaskFolder(ctx, host, tc.task.ID)
	}
	if len(tc.branches) > 0 {
		entry, err := b.openRepo(ctx, tc.branches[0].CodeRepoID)
		if err != nil {
			return "", err
		}
		dir, err := mainWorktree(ctx, entry)
		if err == nil {
			return dir, nil
		}
		if !errors.Is(err, ErrNoMainWorktree) {
			return "", err
		}
	}
	return b.taskDir(tc.task.ID)
}
