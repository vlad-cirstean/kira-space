package ade

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
)

// Ops for the waits and slow steps an agent's tool call runs; each nests under the tool's mcp op.

const (
	opAgentApproval       = "agentApproval"
	opAgentWorktreeRemove = "agentWorktreeRemove"
)

// startAgentOp opens an agent op for taskID; a board without an op log gets a nil op, which every
// Op method accepts.
func (b *TaskBoard) startAgentOp(ctx context.Context, kind, taskID, command string) *oplog.Op {
	op := b.deps.Ops.Start(ctx, oplog.Meta{Category: oplog.CategoryAgent, Kind: kind, Subject: b.opSubject(taskID)})
	if command != "" {
		op.SetCommand(command)
	}
	return op
}

// finishApprovalOp ends an approval op from the user's verdict; partial approval is ok.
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
