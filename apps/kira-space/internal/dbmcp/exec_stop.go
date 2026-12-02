package dbmcp

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// callStop marks that the owner stopped the call's command from the Operations panel. That cancels only
// the run's context, not the request's, so the audit hook cannot see it on ctx.
type callStop struct{ stopped atomic.Bool }

type callStopKey struct{}

func withCallStop(ctx context.Context) (context.Context, *callStop) {
	c := &callStop{}
	return context.WithValue(ctx, callStopKey{}, c), c
}

func markCallStopped(ctx context.Context) {
	if c, ok := ctx.Value(callStopKey{}).(*callStop); ok {
		c.stopped.Store(true)
	}
}

// roundElapsed trims a duration to a readable precision for agent text.
func roundElapsed(d time.Duration) time.Duration {
	if d >= time.Second {
		return d.Round(time.Second)
	}
	return d.Round(time.Millisecond)
}

// execStopText is the agent's sentence for a run the owner stopped or a time cap ended; kind is the
// execOutput.Stopped value. ok is false for any other error.
func execStopText(err error, elapsed time.Duration, limit execcmd.Cap) (text, kind string, ok bool) {
	switch {
	case errors.Is(err, execcmd.ErrStopped):
		return fmt.Sprintf("exec stopped by user after %s; the command may have partly run.", roundElapsed(elapsed)), "user", true
	case errors.Is(err, execcmd.ErrTimeCap):
		return fmt.Sprintf("exec stopped after %s; the command may have partly run. Use a bounded form (--tail, --since, no -f) or ask the owner to stop it.", limit), "timeout", true
	}
	return "", "", false
}

// stoppedResult is the isError result of a stopped run: the sentence, then the output captured so far.
// A user stop marks the audit row cancelled.
func (r execRun) stoppedResult(err error, elapsed time.Duration, limit execcmd.Cap, out execOutput) (*mcp.CallToolResult, bool) {
	text, kind, ok := execStopText(err, elapsed, limit)
	if !ok {
		return nil, false
	}
	if kind == "user" {
		markCallStopped(r.ctx)
	}
	out.ExitCode, out.Stopped = -1, kind
	body := text
	if out.Stdout != "" || out.Stderr != "" {
		if b, merr := json.Marshal(out); merr == nil {
			body += "\n" + string(b)
		}
	}
	res, _, _ := errResult(body)
	return res, true
}
