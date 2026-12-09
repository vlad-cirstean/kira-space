package ade

import (
	"context"
	"errors"
	"fmt"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
)

// mergeGrantTTL bounds a grant whose window never ended it.
const mergeGrantTTL = 6 * time.Hour

// mergeGrant lets one task's agent merge a branch into an integration branch through exec: a
// worktree of target, merge and commit in it, and, when push is set, a push of target. The merge
// dialog begins it; the dialog's turn ending or RecordMerge drops it.
type mergeGrant struct {
	repoID, target string
	push           bool
	until          time.Time
}

// BeginMerge grants the task of branchID the exec git steps of merging that branch into target.
func (b *TaskBoard) BeginMerge(ctx context.Context, branchID, target string, push bool) error {
	sb, err := b.mergeRow(ctx, branchID, target)
	if err != nil {
		return err
	}
	b.mergeGrants.Store(sb.TaskID, mergeGrant{repoID: sb.CodeRepoID, target: target, push: push, until: b.deps.Now().Add(mergeGrantTTL)})
	b.markStateDirty(sb.TaskID, false) // state.yaml now names a folder for the target's worktree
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

// pushesTarget reports whether c is the granted push of the target branch.
func (g mergeGrant) pushesTarget(c execcmd.GitCmd) bool {
	return g.push && c.Op == execcmd.GitPush && c.Branch == g.target && (c.From == "" || c.From == g.target)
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

// gateMergeSite allows what merging into the granted target needs in its worktree.
func (b *TaskBoard) gateMergeSite(ctx context.Context, p *gitPlanned, g mergeGrant) error {
	c := p.cmd
	switch {
	case c.Op == execcmd.GitRead, c.Op == execcmd.GitTree:
		return nil
	case c.Op == execcmd.GitFetch:
		return b.sandboxRemoteRefusal(ctx, p)
	case c.Op == execcmd.GitPush:
		if err := b.sandboxRemoteRefusal(ctx, p); err != nil {
			return err
		}
		if !g.pushesTarget(c) {
			return fmt.Errorf("this merge pushes only %s: git push REMOTE %s", g.target, g.target)
		}
		return nil
	}
	return errors.New("the merge worktree of " + g.target + " takes merge, add, commit, fetch and push of " + g.target + " only")
}
