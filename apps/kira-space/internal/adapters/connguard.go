package adapters

import (
	"context"
	"sync"
	"time"
)

// ConnGuard serialises a pinned postgres/mysqlfamily connection: a 1-slot semaphore plus
// tracked-goroutine and pending-cancel counts.
type ConnGuard struct {
	once sync.Once
	sem  chan struct{}

	m        sync.Mutex
	cond     *sync.Cond
	inFlight int
	cancels  int
}

func (g *ConnGuard) init() {
	g.once.Do(func() {
		g.sem = make(chan struct{}, 1)
		g.cond = sync.NewCond(&g.m)
	})
}

// Lock takes the connection, or fails with E_CANCELLED once ctx is done while queued.
func (g *ConnGuard) Lock(ctx context.Context) error {
	g.init()
	select {
	case g.sem <- struct{}{}:
		return nil
	default:
	}
	select {
	case g.sem <- struct{}{}:
		return nil
	case <-ctx.Done():
		return CheckCancelled(ctx)
	}
}

// Unlock frees the connection; prefer Release from an op's cleanup.
func (g *ConnGuard) Unlock() {
	g.init()
	<-g.sem
}

// Track registers one RunWithAbortRace goroutine touching the connection; call it synchronously
// before the goroutine starts.
func (g *ConnGuard) Track() (done func()) {
	g.init()
	g.m.Lock()
	g.inFlight++
	g.m.Unlock()
	return func() {
		g.m.Lock()
		g.inFlight--
		if g.inFlight == 0 {
			g.cond.Broadcast()
		}
		g.m.Unlock()
	}
}

// WaitInFlight blocks until every tracked goroutine has settled.
func (g *ConnGuard) WaitInFlight() {
	g.init()
	g.m.Lock()
	for g.inFlight > 0 {
		g.cond.Wait()
	}
	g.m.Unlock()
}

// BeginCancel records a pending server-side cancel; call it in the locked step that pops the query.
func (g *ConnGuard) BeginCancel() {
	g.init()
	g.m.Lock()
	g.cancels++
	g.m.Unlock()
}

// EndCancel pairs BeginCancel once the cancel has been delivered or abandoned.
func (g *ConnGuard) EndCancel() {
	g.init()
	g.m.Lock()
	g.cancels--
	if g.cancels == 0 {
		g.cond.Broadcast()
	}
	g.m.Unlock()
}

func (g *ConnGuard) waitIdle() {
	g.m.Lock()
	for g.inFlight > 0 || g.cancels > 0 {
		g.cond.Wait()
	}
	g.m.Unlock()
}

// Release waits for abandoned queries and cancels so none hits the next op, in the background.
func (g *ConnGuard) Release() {
	g.init()
	g.m.Lock()
	busy := g.inFlight > 0 || g.cancels > 0
	g.m.Unlock()
	if !busy {
		g.Unlock()
		return
	}
	go func() {
		g.waitIdle()
		g.Unlock()
	}()
}

// CloseWithin runs graceful when the connection frees, else force on ctx end or grace; force must
// unblock readers.
func (g *ConnGuard) CloseWithin(ctx context.Context, grace time.Duration, graceful, force func()) {
	g.init()
	timer := time.NewTimer(grace)
	defer timer.Stop()
	select {
	case g.sem <- struct{}{}:
		defer func() { <-g.sem }()
		graceful()
	case <-ctx.Done():
		force()
	case <-timer.C:
		force()
	}
}
