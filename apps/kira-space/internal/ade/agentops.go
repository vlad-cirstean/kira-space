package ade

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
)

// agentops.go: ops for the waits and slow steps an agent's tool call runs, so the UI shows what the
// agent waits on. Each op nests under the tool's mcp op, which the handler's ctx carries.

// Agent op kinds (category oplog.CategoryAgent).
const (
	opAgentApproval       = "agentApproval"
	opAgentWorktreeRemove = "agentWorktreeRemove"
)

// startAgentOp opens an agent-category op for taskID; command is shown when non-empty. A board
// without an op log gets a nil op, which every Op method accepts.
func (b *TaskBoard) startAgentOp(ctx context.Context, kind, taskID, command string) *oplog.Op {
	op := b.deps.Ops.Start(ctx, oplog.Meta{Category: oplog.CategoryAgent, Kind: kind, Subject: b.opSubject(taskID)})
	if command != "" {
		op.SetCommand(command)
	}
	return op
}

// finishApprovalOp ends an approval op from the user's verdict. A partial approval is still ok.
func finishApprovalOp(op *oplog.Op, v taskVerdict) {
	switch v {
	case taskApproved:
		op.Finish(oplog.StatusOK, "")
	case taskDenied:
		op.Finish(oplog.StatusCancelled, "denied")
	case taskTimedOut:
		op.Finish(oplog.StatusCancelled, "timeout")
	default:
		op.Finish(oplog.StatusCancelled, "abandoned")
	}
}
