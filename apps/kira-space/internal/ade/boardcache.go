package ade

import (
	"context"
	"slices"
	"sort"
	"sync"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
)

// boardCache holds the shared Board snapshot, in-flight builds and the push coalescer, each tied to
// the gen read at its start.
type boardCache struct {
	gen atomic.Uint64

	mu      sync.Mutex
	snap    *boardSnapshot
	flights map[uint64]*boardFlight

	pushMu    sync.Mutex
	push      boardChanges
	pushTimer *time.Timer

	afterLoad func()
}

type boardSnapshot struct {
	gen   uint64
	at    time.Time
	board adewire.Board
}

type boardFlight struct {
	done  chan struct{}
	board adewire.Board
	err   error
}

const (
	// boardSnapshotFresh bounds how long an unchanged snapshot is served: git moves we did not
	// announce show up within it.
	boardSnapshotFresh = 2 * time.Second
	boardPushWindow    = 30 * time.Millisecond
)

var allChanged = adewire.BoardChangedEvent{Refs: true}

type boardChanges struct {
	any   bool
	refs  bool
	all   bool // some merged change had unknown tasks
	tasks map[string]struct{}
}

func (c *boardChanges) merge(ev adewire.BoardChangedEvent) {
	c.any = true
	c.refs = c.refs || ev.Refs
	if len(ev.TaskIDs) == 0 {
		c.all = true
		return
	}
	if c.tasks == nil {
		c.tasks = make(map[string]struct{}, len(ev.TaskIDs))
	}
	for _, id := range ev.TaskIDs {
		c.tasks[id] = struct{}{}
	}
}

func (c *boardChanges) event() adewire.BoardChangedEvent {
	ev := adewire.BoardChangedEvent{Refs: c.refs}
	if !c.all {
		ev.TaskIDs = make([]string, 0, len(c.tasks))
		for id := range c.tasks {
			ev.TaskIDs = append(ev.TaskIDs, id)
		}
		sort.Strings(ev.TaskIDs)
	}
	return ev
}

// taskChanged is the notification of a change touching only these tasks' own rows.
func taskChanged(ids ...string) adewire.BoardChangedEvent {
	return adewire.BoardChangedEvent{TaskIDs: slices.Clone(ids)}
}

func (b *TaskBoard) invalidateBoard() {
	b.bcache.gen.Add(1)
}

// Board returns the shared snapshot while current and fresh, else joins the current gen's build; a
// caller's cancel ends only its wait.
func (b *TaskBoard) Board(ctx context.Context) (adewire.Board, error) {
	c := &b.bcache
	gen := c.gen.Load()
	c.mu.Lock()
	if s := c.snap; s != nil && s.gen == gen && time.Since(s.at) < boardSnapshotFresh {
		board := s.board
		c.mu.Unlock()
		return board, nil
	}
	fl := c.flights[gen]
	start := fl == nil
	if start {
		fl = &boardFlight{done: make(chan struct{})}
		if c.flights == nil {
			c.flights = map[uint64]*boardFlight{}
		}
		c.flights[gen] = fl
	}
	c.mu.Unlock()
	if start {
		began := time.Now()
		if !b.track() {
			b.finishBoardFlight(gen, fl, began, adewire.Board{}, errBoardClosed)
		} else {
			go func() {
				defer b.untrack()
				board, err := b.buildBoard(b.ctx)
				b.finishBoardFlight(gen, fl, began, board, err)
			}()
		}
	}
	select {
	case <-fl.done:
		return fl.board, fl.err
	case <-ctx.Done():
		return adewire.Board{}, ctx.Err()
	}
}

// finishBoardFlight publishes a build to its joiners and keeps it unless a newer gen's snapshot is
// kept.
func (b *TaskBoard) finishBoardFlight(gen uint64, fl *boardFlight, began time.Time, board adewire.Board, err error) {
	c := &b.bcache
	c.mu.Lock()
	delete(c.flights, gen)
	if err == nil && (c.snap == nil || gen >= c.snap.gen) {
		c.snap = &boardSnapshot{gen: gen, at: began, board: board}
	}
	c.mu.Unlock()
	fl.board, fl.err = board, err
	close(fl.done)
}

// boardLatest is the kept snapshot of any gen, read-only; current is true if nothing invalidated
// it, ok false if none was built.
func (b *TaskBoard) boardLatest() (board adewire.Board, current, ok bool) {
	c := &b.bcache
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.snap == nil {
		return adewire.Board{}, false, false
	}
	return c.snap.board, c.snap.gen == c.gen.Load(), true
}

func (b *TaskBoard) notifyBoard() { b.notifyBoardWith(allChanged) }

// notifyBoardWith invalidates the snapshot at once and pushes ch, merged with changes within
// boardPushWindow.
func (b *TaskBoard) notifyBoardWith(ch adewire.BoardChangedEvent) {
	b.invalidateBoard()
	b.markStateFor(ch)
	c := &b.bcache
	c.pushMu.Lock()
	defer c.pushMu.Unlock()
	c.push.merge(ch)
	if c.pushTimer == nil {
		c.pushTimer = time.AfterFunc(boardPushWindow, b.flushBoardPush)
	}
}

// notifyBoardNow is notifyBoardWith pushing before it returns, for a caller raising a push that
// reads the board.
func (b *TaskBoard) notifyBoardNow(ch adewire.BoardChangedEvent) {
	b.invalidateBoard()
	b.markStateFor(ch)
	c := &b.bcache
	c.pushMu.Lock()
	c.push.merge(ch)
	if c.pushTimer != nil {
		c.pushTimer.Stop()
	}
	ev, _ := b.takeBoardPush()
	c.pushMu.Unlock()
	b.emitBoard(ev)
}

func (b *TaskBoard) flushBoardPush() {
	c := &b.bcache
	tracked := b.track() // before the take, so Idle never sees the gap between take and emit
	c.pushMu.Lock()
	ev, ok := b.takeBoardPush()
	c.pushMu.Unlock()
	if !tracked {
		return
	}
	defer b.untrack()
	if ok { // a notifyBoardNow that stopped this timer too late already took the change
		b.emitBoard(ev)
	}
}

func (b *TaskBoard) takeBoardPush() (adewire.BoardChangedEvent, bool) {
	c := &b.bcache
	if !c.push.any {
		return adewire.BoardChangedEvent{}, false
	}
	ev := c.push.event()
	ev.History = b.history.dirty.Swap(false)
	c.push, c.pushTimer = boardChanges{}, nil
	return ev, true
}

func (b *TaskBoard) emitBoard(ev adewire.BoardChangedEvent) {
	if b.deps.OnBoard != nil {
		b.deps.OnBoard(ev)
	}
	b.updates.boardChanged()
}

func (b *TaskBoard) stopBoardPush() {
	c := &b.bcache
	c.pushMu.Lock()
	defer c.pushMu.Unlock()
	if c.pushTimer != nil {
		c.pushTimer.Stop()
	}
}
