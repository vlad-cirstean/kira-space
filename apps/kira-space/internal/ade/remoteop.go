package ade

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
)

// remoteSlot queues ADE remote ops per repo without holding repoMutex over the network step; slot
// before repoMutex.
func (b *TaskBoard) remoteSlot(codeRepoID string) chan struct{} {
	b.mu.Lock()
	defer b.mu.Unlock()
	s, ok := b.remoteSlots[codeRepoID]
	if !ok {
		s = make(chan struct{}, 1)
		b.remoteSlots[codeRepoID] = s
	}
	return s
}

// slotHeld marks a ctx whose caller holds the remote slot; runRemote skips the wait.
type slotHeld struct{ codeRepoID string }

// holdRemoteSlot waits for the repo's remote slot and returns a ctx marking it held plus its
// release; take the slot before repoMutex.
func (b *TaskBoard) holdRemoteSlot(ctx context.Context, codeRepoID string) (context.Context, func(), error) {
	s := b.remoteSlot(codeRepoID)
	select {
	case s <- struct{}{}:
		return context.WithValue(ctx, slotHeld{codeRepoID}, true), func() { <-s }, nil
	case <-ctx.Done():
		return ctx, func() {}, ctx.Err()
	}
}

// runRemote runs one remote op once the repo's ADE remote slot is free.
func (b *TaskBoard) runRemote(ctx context.Context, codeRepoID string, entry *gitsession.RepoEntry, params gitsession.RemoteOpParams) (gitsession.RemoteOpResult, error) {
	if ctx.Value(slotHeld{codeRepoID}) == nil {
		var release func()
		var err error
		if ctx, release, err = b.holdRemoteSlot(ctx, codeRepoID); err != nil {
			return gitsession.RemoteOpResult{}, err
		}
		defer release()
	}
	return entry.RunRemote(ctx, b.conn, params, gitsession.RemoteDeps{Askpass: b.deps.Askpass})
}
