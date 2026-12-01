package gitrpc

import (
	"context"
	"encoding/json"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// refs.list, status.get, preflight.checkout and preflight.revert — thin dispatch (D20): decode
// params, resolve c's held RepoEntry, call one RepoEntry method, marshal. All four are reads, so
// none of them detach ctx (D8 — that's op.run/undo.run's own concern, ops.go).

func (r *Router) handleRefsList(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	return handleRepoCall(ctx, c, "refs.list", params,
		func(p RefsListParams) (string, error) {
			if p.RepoID == "" {
				return "", ipcerr.Contract("gitrpc: refs.list: repoId is required")
			}
			return p.RepoID, nil
		},
		func(ctx context.Context, entry *gitsession.RepoEntry, _ RefsListParams) (gitsession.RefsResult, error) {
			result, err := entry.Refs(ctx)
			if err != nil {
				return gitsession.RefsResult{}, mapGitError(err)
			}
			return result, nil
		},
	)
}

func (r *Router) handleStatusGet(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	return handleRepoCall(ctx, c, "status.get", params,
		func(p StatusGetParams) (string, error) {
			if p.RepoID == "" {
				return "", ipcerr.Contract("gitrpc: status.get: repoId is required")
			}
			return p.RepoID, nil
		},
		func(ctx context.Context, entry *gitsession.RepoEntry, _ StatusGetParams) (gitpreflight.StatusSummary, error) {
			result, err := entry.Status(ctx)
			if err != nil {
				return gitpreflight.StatusSummary{}, mapGitError(err)
			}
			return result, nil
		},
	)
}

func (r *Router) handlePreflightCheckout(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	return handleRepoCall(ctx, c, "preflight.checkout", params,
		func(p PreflightCheckoutParams) (string, error) {
			if p.RepoID == "" || p.Target == "" || (p.Mode != "switch" && p.Mode != "detach") {
				return "", ipcerr.Contract("gitrpc: preflight.checkout: repoId, target and a valid mode are required")
			}
			// F1 (P108 Part 16 review), defense in depth: gitsession's own validOpArg is the real
			// guard (target reaches RewrittenPathsArgs as a bare argv token) — reject here too so a
			// malformed target never leaves this boundary in the first place.
			if err := validRefArg("target", p.Target); err != nil {
				return "", err
			}
			return p.RepoID, nil
		},
		func(ctx context.Context, entry *gitsession.RepoEntry, p PreflightCheckoutParams) (gitpreflight.CheckoutPreflight, error) {
			result, err := entry.PreflightCheckout(ctx, p.Target, p.Mode)
			if err != nil {
				return gitpreflight.CheckoutPreflight{}, mapGitError(err)
			}
			return result, nil
		},
	)
}
