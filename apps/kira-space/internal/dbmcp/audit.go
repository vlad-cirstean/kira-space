package dbmcp

import (
	"context"
	"errors"
	"regexp"
	"time"

	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/mcpcall"
)

// Audit statuses of a finished tool call.
const (
	AuditOK        = "ok"
	AuditError     = "error"
	AuditRefused   = "refused"
	AuditCancelled = "cancelled"
)

// AuditCall is a session-server tool call at its start; Args is the raw arguments JSON.
type AuditCall struct {
	ID       string
	Identity SessionIdentity
	Tool     string
	Args     []byte
	Started  time.Time
}

// AuditEnd is a call's verdict: ErrCode is set for adapter or ipcerr codes, then ErrText is raw and
// never stored.
type AuditEnd struct {
	ID      string
	Status  string
	ErrCode string
	ErrText string
	Ended   time.Time
}

// Auditor records agent sessions' tool calls; only the session server has one.
type Auditor interface {
	CallStarted(AuditCall)
	CallFinished(AuditEnd)
}

// AuditErrorText is the fixed wording stored for a coded failure; the adapter message can echo the
// value, so never kept.
func AuditErrorText(code string) string { return code + ": failed (message not recorded)" }

var errCodePrefix = regexp.MustCompile(`^(E_[A-Z0-9_]+): `)

// auditHook opens an audit row per tools/call and stamps its id on the request origin, linking
// raised approvals.
func (s *Server) auditHook(ctx context.Context, c mcpcall.Call) (context.Context, func(bool, string, error)) {
	noop := func(bool, string, error) {}
	id, ok := SessionFrom(ctx)
	if !ok || id.TaskID == "" || s.cfg.Audit == nil {
		return ctx, noop
	}
	callID := ids.NewID()
	s.cfg.Audit.CallStarted(AuditCall{ID: callID, Identity: id, Tool: c.Tool, Args: c.Args, Started: time.Now()})
	origin := originFrom(ctx)
	origin.CallID = callID
	ctx = context.WithValue(ctx, originContextKey, origin)
	ctx, stop := withCallStop(ctx)
	return ctx, func(isError bool, text string, err error) {
		end := AuditEnd{ID: callID, Ended: time.Now()}
		switch {
		case stop.stopped.Load():
			end.Status = AuditCancelled
		case err != nil && !errors.Is(err, context.Canceled):
			end.Status, end.ErrText = AuditError, "internal error"
		case errors.Is(ctx.Err(), context.Canceled):
			end.Status = AuditCancelled
		case isError:
			if m := errCodePrefix.FindStringSubmatch(text); m != nil {
				end.Status, end.ErrCode = AuditError, m[1]
			} else {
				end.Status, end.ErrText = AuditRefused, text
			}
		default:
			end.Status = AuditOK
		}
		s.cfg.Audit.CallFinished(end)
	}
}
