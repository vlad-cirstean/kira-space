package ade

import (
	"context"
	"time"
)

// mergeGrantTTL bounds a grant whose window never ended it.
const mergeGrantTTL = 6 * time.Hour

// mergeGrant lets one task's agent merge a branch into an integration branch: state worktree.add of
// target; the merge itself runs in Bash. The merge dialog begins it; the dialog's turn ending or
// RecordMerge drops it.
type mergeGrant struct {
	repoID, target string
	until          time.Time
}

// BeginMerge grants the task of branchID the git steps of merging that branch into target.
func (b *TaskBoard) BeginMerge(ctx context.Context, branchID, target string) error {
	sb, err := b.mergeRow(ctx, branchID, target)
	if err != nil {
		return err
	}
	b.mergeGrants.Store(sb.TaskID, mergeGrant{repoID: sb.CodeRepoID, target: target, until: b.deps.Now().Add(mergeGrantTTL)})
	return nil
}

// EndMerge drops the merge grant of branchID's task; none is fine.
func (b *TaskBoard) EndMerge(branchID string) error {
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return err
	}
	for _, r := range live {
		if r.ID == branchID {
			b.mergeGrants.Delete(r.TaskID)
			b.markStateDirty(r.TaskID, false)
		}
	}
	return nil
}

// mergeGrantOf is the task's live grant.
func (b *TaskBoard) mergeGrantOf(taskID string) (mergeGrant, bool) {
	v, ok := b.mergeGrants.Load(taskID)
	if !ok {
		return mergeGrant{}, false
	}
	g := v.(mergeGrant)
	if !b.deps.Now().Before(g.until) {
		return mergeGrant{}, false
	}
	return g, true
}

// mergeFolder is the worktree holding g.target, other than the repo's main checkout.
func (b *TaskBoard) mergeFolder(ctx context.Context, g mergeGrant, rootPath string) (string, error) {
	entry, err := b.openRepo(ctx, g.repoID)
	if err != nil {
		return "", err
	}
	inv, err := entry.BranchInventory(ctx)
	if err != nil {
		return "", err
	}
	for _, r := range inv {
		if r.Remote == "" && r.Short == g.target && r.WorktreePath != "" && evalDir(r.WorktreePath) != evalDir(rootPath) {
			return evalDir(r.WorktreePath), nil
		}
	}
	return "", nil
}
