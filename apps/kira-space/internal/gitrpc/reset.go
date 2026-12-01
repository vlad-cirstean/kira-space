package gitrpc

import (
	"context"
	"encoding/json"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// preflight.reset and preflight.cherryPick — thin dispatch (matching refs.go's own shape for
// this exact category of handler): decode params, resolve c's held RepoEntry, call one RepoEntry
// method, marshal. Both are reads, so neither detaches ctx (that's op.run/undo.run's own
// concern, ops.go).

func (r *Router) handlePreflightReset(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	return handleRepoCall(ctx, c, "preflight.reset", params,
		func(p PreflightResetParams) (string, error) {
			if p.RepoID == "" || p.Target == "" || (p.Mode != "soft" && p.Mode != "mixed" && p.Mode != "hard") {
				return "", ipcerr.Contract("gitrpc: preflight.reset: repoId, target and a valid mode are required")
			}
			return p.RepoID, nil
		},
		func(ctx context.Context, entry *gitsession.RepoEntry, p PreflightResetParams) (gitpreflight.ResetPreflight, error) {
			result, err := entry.PreflightReset(ctx, p.Target, p.Mode)
			if err != nil {
				return gitpreflight.ResetPreflight{}, mapGitError(err)
			}
			return result, nil
		},
	)
}
