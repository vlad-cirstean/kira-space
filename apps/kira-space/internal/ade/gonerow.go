package ade

import (
	"context"
	"fmt"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// dropGoneRow takes a row whose own worktree folder is gone off the task when its branch is merged
// or deleted: the same detach as Remove branch, without a worktree removal. A busy row waits for a
// later pass; a branch with unmerged work keeps its row. The task mutex is held.
func (b *TaskBoard) dropGoneRow(ctx context.Context, rec model.CodeRepo, row model.AdeTaskBranch, entry *gitsession.RepoEntry, snap *reconSnap) string {
	if host, err := b.hostOfTask(row.TaskID); err != nil || host != "" || b.wtops.busy(row.ID) {
		return ""
	}
	// No remove preflight: the folder is already gone, so only the busy check applies.
	tc, _, err := b.editableRow(ctx, row.TaskID, row.ID)
	if err != nil {
		return ""
	}
	why := b.goneVerdict(ctx, entry, snap, row)
	if why == "" {
		return ""
	}
	op := b.startAgentOp(ctx, opAgentReconcile, row.TaskID, "remove "+row.Name+": worktree gone, branch "+why)
	if err := b.deps.Tasks.DetachBranch(row.ID, b.replacementDraft(tc, row), b.deps.Now().UnixMilli()); err != nil {
		op.Finish(oplog.StatusError, err.Error())
		return ""
	}
	b.afterDetach(ctx, row)
	op.Finish(oplog.StatusOK, "")
	b.markStateDirty(row.TaskID, false)
	snap.moved()
	b.repoMoved(rec.ID)
	b.notifyBoard()
	return fmt.Sprintf("the task row of %s left the task: worktree gone, branch %s", row.Name, why)
}

// goneVerdict is "deleted" when no ref of the row's branch is left, "merged" when its tip sits in
// main or in the row's base, else "". A pass whose tip, main and base all stay asks git nothing.
func (b *TaskBoard) goneVerdict(ctx context.Context, entry *gitsession.RepoEntry, snap *reconSnap, row model.AdeTaskBranch) string {
	inv, err := snap.inventory(ctx)
	if err != nil {
		return ""
	}
	remote, _ := entry.DefaultRemote(ctx)
	ref, ok := resolveQueuedRef(inv, row.Name, remote)
	if !ok {
		return "deleted"
	}
	_, mainTip, hasMain, _ := entry.MainRefIn(ctx, inv)
	baseTip := ""
	if base, ok := resolveBaseRow(inv, row.Base, remote); ok && row.Base != "" {
		baseTip = base.Tip
	}
	key := ref.Tip + "\x00" + mainTip + "\x00" + baseTip
	if b.seenIs(seenGone, row.ID, key) {
		return ""
	}
	b.setSeen(seenGone, row.ID, key)
	for _, into := range []string{mainTip, baseTip} {
		if into == "" || (into == mainTip && !hasMain) {
			continue
		}
		if in, err := entry.IsAncestor(ctx, ref.Tip, into); err == nil && in {
			return "merged"
		}
	}
	return ""
}

// pruneGone forgets the gone-row memo of rows that left the board.
func (b *TaskBoard) pruneGone(snap *reconSnap) {
	live, err := snap.liveRows()
	if err != nil {
		return
	}
	keep := make([]string, len(live))
	for i, row := range live {
		keep[i] = row.ID
	}
	b.pruneSeen(seenGone, keep)
}
