package ade

import "log/slog"

// startDetails runs at app start: finish interrupted writes, drop taskless proofs, then mirror
// every live task.
func (b *TaskBoard) startDetails() {
	df := b.files
	if df == nil {
		return
	}
	defer b.startIdleWatch()
	if err := df.svc.Recover(b.ctx); err != nil {
		slog.Error("ade: recover task files", "scope", "ade", "err", err)
	}
	if links := b.proofLinks(); links != nil {
		links.PurgeTaskless()
	}
	live, err := b.deps.Tasks.ListLive()
	if err != nil {
		slog.Error("ade: list tasks for files", "scope", "ade", "err", err)
		return
	}
	for _, t := range live {
		if b.ctx.Err() != nil {
			return
		}
		mu := b.taskMu(t.ID)
		mu.Lock()
		b.mirrorTask(t.ID, mirrorOpts{})
		mu.Unlock()
	}
}
