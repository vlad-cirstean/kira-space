package ade

import (
	"context"
	"errors"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
)

// archived.go reads an archived task (task and branch rows, no host call) and restores it (P399, P787).

// ArchivedTask returns the archived task and its branch rows, detached ones included. Change
// requests and branch URLs come from the Details artifacts; review comments return on Restore.
func (b *TaskBoard) ArchivedTask(taskID string) (adewire.ArchivedTask, error) {
	t, err := b.deps.Tasks.GetTask(taskID)
	if err != nil {
		return adewire.ArchivedTask{}, err
	}
	if t.ArchivedAt == nil {
		return adewire.ArchivedTask{}, invalid("task is not archived")
	}
	rows, err := b.deps.Tasks.BranchesOfTask(taskID)
	if err != nil {
		return adewire.ArchivedTask{}, err
	}
	runs, err := b.deps.Tasks.RunsOfTask(taskID)
	if err != nil {
		return adewire.ArchivedTask{}, err
	}
	reviews, err := b.deps.Tasks.Reviews()
	if err != nil {
		return adewire.ArchivedTask{}, err
	}
	ids := make([]string, 0, len(rows))
	for _, r := range rows {
		ids = append(ids, r.ID)
	}
	wt := b.toWireTask(t, ids, runs, reviews)
	wt.Notes = b.userNotes(taskID)
	b.decorateTask(&wt, t, b.liveWorkflows())

	out := adewire.ArchivedTask{Task: wt, ArchivedAt: *t.ArchivedAt, Branches: make([]adewire.ArchivedBranch, 0, len(rows))}
	for _, r := range rows {
		out.Branches = append(out.Branches, adewire.ArchivedBranch{
			ID: r.ID, CodeRepoID: r.CodeRepoID, Name: r.Name, AddedAt: r.AddedAt,
			Removed: r.ArchivedAt == nil || *r.ArchivedAt != *t.ArchivedAt,
		})
	}
	return out, nil
}

// RestoreTask unarchives the task into Later. Worktrees come back on next launch (ensureWorktree).
func (b *TaskBoard) RestoreTask(ctx context.Context, taskID string) (adewire.Task, error) {
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	err := b.deps.Tasks.RestoreTask(taskID)
	b.touchHistory()
	if err != nil {
		var held *repos.BranchHeldError
		switch {
		case errors.As(err, &held):
			return adewire.Task{}, invalid("cannot restore: branch %s is on task %q", held.Branch, held.TaskTitle)
		case errors.Is(err, repos.ErrTaskNotArchived):
			return adewire.Task{}, invalid("task is not archived")
		}
		return adewire.Task{}, err
	}
	b.goTracked(func() { b.rewatchRestored(taskID) })
	b.notifyBoard()
	b.notifySessions()
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return adewire.Task{}, err
	}
	b.restoreReviewComments(ctx, tc.branches)
	runs, err := b.deps.Tasks.RunsOfTask(taskID)
	if err != nil {
		return adewire.Task{}, err
	}
	reviews, err := b.deps.Tasks.Reviews()
	if err != nil {
		return adewire.Task{}, err
	}
	ids := make([]string, 0, len(tc.branches))
	for _, br := range tc.branches {
		ids = append(ids, br.ID)
	}
	wt := b.toWireTask(tc.task, ids, runs, reviews)
	wt.Notes = b.userNotes(taskID)
	b.decorateTask(&wt, tc.task, b.liveWorkflows())
	return wt, nil
}
