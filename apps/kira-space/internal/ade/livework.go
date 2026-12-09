package ade

import (
	"context"
	"maps"
	"slices"

	"golang.org/x/sync/errgroup"
)

// LiveRunIDs are the runs in flight in this process, sorted, from memory.
func (b *TaskBoard) LiveRunIDs() []string {
	b.runMu.Lock()
	ids := slices.Collect(maps.Keys(b.live))
	b.runMu.Unlock()
	slices.Sort(ids)
	return ids
}

// StopLiveRuns stops every live run, each recorded as stopped by the user. A run that ends on its
// own meanwhile is not an error.
func (b *TaskBoard) StopLiveRuns(ctx context.Context) error {
	return b.StopRuns(ctx, b.LiveRunIDs())
}

// StopRuns stops the named runs the same way; one that is not live is skipped.
func (b *TaskBoard) StopRuns(ctx context.Context, ids []string) error {
	var g errgroup.Group
	for _, id := range ids {
		if !slices.Contains(b.LiveRunIDs(), id) {
			continue
		}
		g.Go(func() error {
			err := b.StopRun(ctx, id)
			if err != nil && !slices.Contains(b.LiveRunIDs(), id) {
				return nil // it ended on its own meanwhile
			}
			return err
		})
	}
	return g.Wait()
}

// BeginQuit ends the board's context ahead of Close: a run that ends after this leaves its row
// running for the next start to settle, however its child ended.
func (b *TaskBoard) BeginQuit() { b.cancel() }
