// v0.5 minor bump: drop this file.

package ade

import (
	"log/slog"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
)

// dropTaskYAML deletes the task.yaml copies earlier v0.3 and v0.4 releases mirrored: file, index
// row and intent. A failure, such as a stopped host, keeps the row for the next start.
func (b *TaskBoard) dropTaskYAML() {
	const name = "task.yaml"
	ids, err := b.deps.TaskFiles.TasksWith(name)
	if err != nil {
		slog.Debug("ade: list task.yaml copies", "scope", "ade", "err", err)
		return
	}
	for _, id := range ids {
		if b.ctx.Err() != nil {
			return
		}
		mu := b.taskMu(id)
		mu.Lock()
		// Opened first: Service.Delete opens under the board context, which starts a stopped host.
		if _, err = b.files.openCtx(withoutHostStart(b.ctx), id); err == nil {
			err = b.files.svc.Delete(b.ctx, id, name, string(taskfiles.RoleKira), nil)
		}
		mu.Unlock()
		if err != nil {
			slog.Debug("ade: delete task.yaml copy", "scope", "ade", "task", id, "err", err)
		}
	}
}
