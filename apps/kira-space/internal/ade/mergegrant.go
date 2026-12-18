package ade

import (
	"context"
	"time"
)

// mergeGrantTTL bounds a grant whose window never ended it.
const mergeGrantTTL = 6 * time.Hour

// mergeGrant keeps the target worktree of a merge out of passive placement; the merge runs in Bash.
// The merge dialog begins it; the dialog's turn ending or RecordMerge drops it.
type mergeGrant struct {
	repoID, target string
	until          time.Time
}

// BeginMerge keeps the target worktree of merging branchID into target out of passive placement
// while the merge runs in Bash.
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
