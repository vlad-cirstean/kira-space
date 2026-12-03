package gitrpc

import (
	"context"
	"encoding/json"
	"errors"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// op.run is the write method: it runs RunOp under context.WithoutCancel, so a disconnect or
// `cancel` never kills a write in flight.

func (r *Router) handleOpRun(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	return handleRepoCall(ctx, c, "op.run", params,
		func(p OpRunParams) (string, error) {
			if p.RepoID == "" || p.Op.Kind == "" {
				return "", ipcerr.Contract("gitrpc: op.run: repoId and op.kind are required")
			}
			return p.RepoID, nil
		},
		func(ctx context.Context, entry *gitsession.RepoEntry, p OpRunParams) (gitsession.OpResult, error) {
			result, err := entry.RunOp(context.WithoutCancel(ctx), c.ID, c.ClientLabel, p.Op)
			if err != nil {
				var unserved gitsession.ErrUnservedOpKind
				if errors.As(err, &unserved) {
					// An unserved kind names itself in the error: never a stub, same
					// E_UNKNOWN_METHOD as the router.
					return gitsession.OpResult{}, ipcerr.T(ipcerr.CodeUnknownMethod, "backend.space.gitrpc.unknownMethod.body", map[string]string{"method": "op.run " + unserved.Kind})
				}
				// validOpArg's refusals are client input errors, not git spawn failures.
				if errors.Is(err, gitsession.ErrInvalidOpArg) {
					return gitsession.OpResult{}, ipcerr.BadRequest("gitrpc: op.run: " + err.Error())
				}
				return gitsession.OpResult{}, mapGitError(err)
			}
			return result, nil
		},
	)
}
