package appwire

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// newDbSource records the block's database ops in the operation log.
func (w *Wired) newDbSource() *oplog.DbSource {
	repositories := w.Repos
	return oplog.NewDbSource(w.Git.opLog, repositories.OpLog.PruneCategory, func() int {
		s, err := repositories.Settings.GetAll()
		if err != nil {
			return model.DefaultSettings().Advanced.OpLogRetentionDays
		}
		return s.Advanced.OpLogRetentionDays
	})
}
