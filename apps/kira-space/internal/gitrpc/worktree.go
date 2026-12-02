package gitrpc

import (
	"context"
	"encoding/json"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpath"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// worktree support. worktree.list/preflight.worktreeAdd/preflight.worktreeRemove are reads and stay
// on the request ctx, matching refs.go/reset.go's own shape for this category of handler.

func (r *Router) handleWorktreeList(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	return handleRepoCall(ctx, c, "worktree.list", params,
		func(p WorktreeListParams) (string, error) {
			if err := requireNonEmpty("worktree.list", "repoId", p.RepoID); err != nil {
				return "", err
			}
			return p.RepoID, nil
		},
		func(ctx context.Context, entry *gitsession.RepoEntry, _ WorktreeListParams) (WorktreeListResult, error) {
			list, err := entry.Worktrees(ctx)
			if err != nil {
				return WorktreeListResult{}, mapGitError(err)
			}
			return WorktreeListResult{Worktrees: list}, nil
		},
	)
}

func (r *Router) handlePreflightWorktreeAdd(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	return handleRepoCall(ctx, c, "preflight.worktreeAdd", params,
		func(p PreflightWorktreeAddParams) (string, error) {
			if p.RepoID == "" || p.Path == "" || (p.Mode != "existingBranch" && p.Mode != "newBranch" && p.Mode != "detach") {
				return "", ipcerr.Contract("gitrpc: preflight.worktreeAdd: repoId, path and a valid mode are required")
			}
			return p.RepoID, nil
		},
		func(ctx context.Context, entry *gitsession.RepoEntry, p PreflightWorktreeAddParams) (gitpreflight.WorktreeAddPreflight, error) {
			path := gitpath.CleanNFC(p.Path) // G27 D5d: a client-supplied directory param (D2 tier 1).
			result, err := entry.WorktreeAddPreflight(ctx, gitsession.WorktreeAddParams{
				Path: path, Mode: p.Mode, Branch: p.Branch, StartPoint: p.StartPoint,
			})
			if err != nil {
				return gitpreflight.WorktreeAddPreflight{}, mapGitError(err)
			}
			return result, nil
		},
	)
}

func (r *Router) handlePreflightWorktreeRemove(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	return handleRepoCall(ctx, c, "preflight.worktreeRemove", params,
		func(p PreflightWorktreeRemoveParams) (string, error) {
			if err := requireNonEmpty("preflight.worktreeRemove", "repoId", p.RepoID, "path", p.Path); err != nil {
				return "", err
			}
			return p.RepoID, nil
		},
		func(ctx context.Context, entry *gitsession.RepoEntry, p PreflightWorktreeRemoveParams) (gitpreflight.WorktreeRemovePreflight, error) {
			path := gitpath.CleanNFC(p.Path) // G27 D5d: a client-supplied directory param (D2 tier 1).
			result, err := entry.WorktreeRemovePreflight(ctx, path)
			if err != nil {
				return gitpreflight.WorktreeRemovePreflight{}, mapGitError(err)
			}
			return result, nil
		},
	)
}
