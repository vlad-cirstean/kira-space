package ade

import (
	"sync"

	"golang.org/x/sync/errgroup"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// perRepo runs fn over rows: different repos concurrently, bounded by boardFanOut; one repo's rows
// in order, stopping that repo at its first error. A failure never cancels another repo's git.
// Errors come back by branch id.
func (b *TaskBoard) perRepo(rows []model.AdeTaskBranch, fn func(model.AdeTaskBranch) error) map[string]error {
	repoIDs, byRepo := branchesByRepo(rows)
	var mu sync.Mutex
	errs := map[string]error{}
	var g errgroup.Group
	g.SetLimit(boardFanOut)
	for _, id := range repoIDs {
		g.Go(func() error {
			for _, sb := range byRepo[id] {
				if err := fn(sb); err != nil {
					mu.Lock()
					errs[sb.ID] = err
					mu.Unlock()
					return nil
				}
			}
			return nil
		})
	}
	_ = g.Wait()
	return errs
}
