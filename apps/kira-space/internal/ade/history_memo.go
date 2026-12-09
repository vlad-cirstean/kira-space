package ade

import (
	"sync"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
)

// historyMemoTTL bounds how long the history wire is reused; it covers rows changed behind the
// engine's back.
const historyMemoTTL = 30 * time.Second

// historyMemo caches the board's history entries; archived rows change rarely.
type historyMemo struct {
	gen atomic.Uint64
	// dirty marks a change the next board push has not announced yet.
	dirty atomic.Bool

	mu      sync.Mutex
	built   uint64
	at      time.Time
	entries []adewire.HistoryEntry
	ok      bool
}

// touchHistory drops the memo after any write that can change an archived task.
func (b *TaskBoard) touchHistory() {
	b.history.gen.Add(1)
	b.history.dirty.Store(true)
}

// History is the archived tasks; the board snapshot leaves them out.
func (b *TaskBoard) History() (adewire.HistoryResult, error) {
	entries, err := b.historyEntries()
	return adewire.HistoryResult{History: entries}, err
}

// historyEntries returns the history wire, reading archived rows only on a memo miss; the slice is
// shared read-only.
func (b *TaskBoard) historyEntries() ([]adewire.HistoryEntry, error) {
	h := &b.history
	gen := h.gen.Load()
	h.mu.Lock()
	if h.ok && h.built == gen && time.Since(h.at) < historyMemoTTL {
		out := h.entries
		h.mu.Unlock()
		return out, nil
	}
	h.mu.Unlock()
	archived, err := b.deps.Tasks.ListArchived()
	if err != nil {
		return nil, err
	}
	branches, err := b.deps.Tasks.BranchesArchived()
	if err != nil {
		return nil, err
	}
	out := toWireHistory(archived, branches)
	h.mu.Lock()
	if h.gen.Load() == gen {
		h.built, h.at, h.entries, h.ok = gen, time.Now(), out, true
	}
	h.mu.Unlock()
	return out, nil
}
