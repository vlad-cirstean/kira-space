package ade

import (
	"context"
	"errors"
	"sync"
	"time"
)

// Per-setup cancel registry for stop and Archive; a cause says why, app quit has none.

var (
	errStopped     = errors.New("stopped by you")
	errBoardClosed = errors.New("the task board is closed")
	errArchived    = errors.New("task archived")
)

// stopWait bounds a stop's wait for process exit; a var so tests can shorten it.
var stopWait = 15 * time.Second

type liveRun struct {
	cancel context.CancelCauseFunc
	done   chan struct{} // closed once the run's outcome is recorded
}

func (b *TaskBoard) beginLiveLocked(m map[string]*liveRun, id string) (context.Context, func()) {
	ctx, cancel := context.WithCancelCause(b.ctx)
	lr := &liveRun{cancel: cancel, done: make(chan struct{})}
	m[id] = lr
	return ctx, func() {
		b.runMu.Lock()
		delete(m, id)
		b.runMu.Unlock()
		cancel(nil)
		close(lr.done)
	}
}

// cancelLive cancels id with cause and returns a channel closed when it ended; nil if id is not
// live.
func (b *TaskBoard) cancelLive(m map[string]*liveRun, id string, cause error) <-chan struct{} {
	b.runMu.Lock()
	lr := m[id]
	b.runMu.Unlock()
	if lr == nil {
		return nil
	}
	lr.cancel(cause)
	return lr.done
}

// awaitEnd waits for a cancelled run's outcome; never hold a task mutex, which the run's completion
// takes.
func (b *TaskBoard) awaitEnd(done <-chan struct{}) error {
	if done == nil {
		return nil
	}
	select {
	case <-done:
		return nil
	case <-time.After(stopWait):
		return invalid("the process did not stop in time")
	}
}

func (b *TaskBoard) beginArchive(taskID string) func() {
	b.runMu.Lock()
	b.archiving[taskID]++
	b.runMu.Unlock()
	return func() {
		b.runMu.Lock()
		defer b.runMu.Unlock()
		if b.archiving[taskID]--; b.archiving[taskID] <= 0 {
			delete(b.archiving, taskID)
		}
	}
}

func (b *TaskBoard) checkNotArchiving(taskID string) error {
	b.runMu.Lock()
	defer b.runMu.Unlock()
	if b.archiving[taskID] > 0 {
		return invalid("task is being archived")
	}
	return nil
}

// beginProvision registers a worktree create running outside the task lock; it refuses while the
// task archives, and ArchiveTask waits for the ones already running.
func (b *TaskBoard) beginProvision(taskID string) (func(), error) {
	b.runMu.Lock()
	defer b.runMu.Unlock()
	if b.archiving[taskID] > 0 {
		return nil, invalid("task is being archived")
	}
	wg := b.provisioning[taskID]
	if wg == nil {
		wg = &sync.WaitGroup{}
		b.provisioning[taskID] = wg
	}
	wg.Add(1)
	return wg.Done, nil
}

// awaitProvisions waits for the creates beginProvision registered; call it after beginArchive,
// which stops new ones.
func (b *TaskBoard) awaitProvisions(taskID string) {
	b.runMu.Lock()
	wg := b.provisioning[taskID]
	delete(b.provisioning, taskID)
	b.runMu.Unlock()
	if wg != nil {
		wg.Wait()
	}
}
