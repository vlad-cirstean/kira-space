package ade

import (
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
)

// Worktree ops in flight, and the last failure of one, per branch row. Memory only: an op dies
// with the app, and the board overlays this on the cached facts.
type wtOps struct {
	mu   sync.Mutex
	op   map[string]string // branch id to "creating" | "removing"
	fail map[string]string // branch id to the last failure text
}

const (
	wtCreating = "creating"
	wtRemoving = "removing"
)

// beginWorktreeOp marks the row's worktree op and returns what ends it: end(nil) clears the row's
// state, end(err) keeps the failure to show.
func (b *TaskBoard) beginWorktreeOp(branchID, op string) (end func(err error)) {
	b.wtops.mu.Lock()
	if b.wtops.op == nil {
		b.wtops.op, b.wtops.fail = map[string]string{}, map[string]string{}
	}
	b.wtops.op[branchID] = op
	delete(b.wtops.fail, branchID)
	b.wtops.mu.Unlock()
	b.notifyBoard()
	return func(err error) {
		b.wtops.mu.Lock()
		delete(b.wtops.op, branchID)
		if err != nil {
			b.wtops.fail[branchID] = trimInvalid(err)
		}
		b.wtops.mu.Unlock()
		b.notifyBoard()
	}
}

// withWorktreeOp overlays the row's op state on its wire branch.
func (b *TaskBoard) withWorktreeOp(wb adewire.Branch) adewire.Branch {
	b.wtops.mu.Lock()
	defer b.wtops.mu.Unlock()
	wb.WorktreeOp, wb.WorktreeError = b.wtops.op[wb.ID], b.wtops.fail[wb.ID]
	return wb
}

// forgetRows drops the in-memory worktree op, failure and push baseline of rows that left the
// board.
func (b *TaskBoard) forgetRows(rowIDs ...string) {
	b.wtops.mu.Lock()
	for _, id := range rowIDs {
		delete(b.wtops.op, id)
		delete(b.wtops.fail, id)
	}
	b.wtops.mu.Unlock()
	b.mu.Lock()
	for _, id := range rowIDs {
		delete(b.pushes.tips, id)
	}
	b.mu.Unlock()
}
