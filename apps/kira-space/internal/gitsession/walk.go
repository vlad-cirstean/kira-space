package gitsession

import (
	"context"
	"fmt"
	"sync"
	"sync/atomic"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/logsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitstore"
)

// StreamChunk is one packed slice of commits plus graph.stream's envelope.
type StreamChunk struct {
	Seq       int
	From, To  int
	Source    string // "git" | "cache"
	Remaining int
	Exhausted bool
	Packed    gitstore.PackedChunk
}

// Walk is one connection's paging state, so two windows at different depths do not share a session.
type Walk struct {
	entry    *RepoEntry
	gitPath  string
	spec     porcelain.WalkSpec
	keepRows int
	pageSize int

	// precomputedTotal is a known rev-list --count, consumed by the next resetLocked: only the
	// first open benefits.
	precomputedTotal *int

	mu    sync.Mutex
	log   *logsession.Session
	store *gitstore.Store
	// marks maps a boundary row to the dictionary size once its chunks were sent: a delta per row,
	// never a running cursor.
	marks         map[int]int
	nextSeq       int
	lastRemaining int

	// staleRefs/staleRefresh are set by the watcher fan-out and graph.refresh and must never take
	// mu (the subscriber must not block behind a page read).
	staleRefs    atomic.Bool
	staleRefresh atomic.Bool

	// searchCancel cancels the in-flight search.run scan; searchGen tells "my scan finished" from
	// "a newer scan installed its cancel".
	searchCancel context.CancelFunc
	searchGen    uint64

	// disposed is set once by dispose(): a handler holding this *Walk past CloseRepo would spawn a
	// `git log` nothing closes.
	disposed bool
}

func newWalk(entry *RepoEntry, gitPath string, spec porcelain.WalkSpec, pageSize int, precomputedTotal *int) *Walk {
	w := &Walk{entry: entry, gitPath: gitPath, spec: spec, pageSize: pageSize, precomputedTotal: precomputedTotal}
	w.resetLocked()
	return w
}

// matchesSpec reports whether spec is the rev-set selection this walk was built with; a mismatch
// rebuilds.
func (w *Walk) matchesSpec(spec porcelain.WalkSpec) bool {
	if w.spec.Scope != spec.Scope || w.spec.IncludeStash != spec.IncludeStash {
		return false
	}
	// ExcludeStash joins the comparison so flipping kiraSpace.stash.showInGraph reopens the walk.
	if w.spec.ExcludeStash != spec.ExcludeStash {
		return false
	}
	if (w.spec.Range == nil) != (spec.Range == nil) {
		return false
	}
	if w.spec.Range != nil && *w.spec.Range != *spec.Range {
		return false
	}
	if len(w.spec.StashShas) != len(spec.StashShas) {
		return false
	}
	for i := range w.spec.StashShas {
		if w.spec.StashShas[i] != spec.StashShas[i] {
			return false
		}
	}
	return true
}

func walkDir(s gitclient.RepoSummary) string {
	if s.IsBare {
		return s.GitDir
	}
	return s.Root
}

func (w *Walk) resetLocked() {
	if w.disposed {
		return
	}
	if w.log != nil {
		w.log.Close()
	}
	// A rebuild invalidates any scan reading the old rev set: cancel it.
	if w.searchCancel != nil {
		w.searchCancel()
		w.searchCancel = nil
	}
	// Rows loaded before the reset; the next Stream re-reads that many so Show more pages survive a
	// refresh.
	if w.store != nil && w.store.RowCount() > w.keepRows {
		w.keepRows = w.store.RowCount()
	}
	w.store = gitstore.New()
	w.marks = map[int]int{0: 0}
	w.nextSeq = 0
	w.lastRemaining = 0
	w.log = logsession.Open(logsession.Deps{
		Runner:  w.entry.Repo.Runner(),
		GitPath: w.gitPath,
		Dir:     walkDir(w.entry.Summary),
		Read:    w.entry.Repo.Read,
	}, logsession.Options{Walk: w.spec, PageSize: w.pageSize, PrecomputedTotal: w.precomputedTotal})
	w.precomputedTotal = nil
	w.staleRefs.Store(false)
	w.staleRefresh.Store(false)
}

// ensureFreshLocked clears staleRefs/staleRefresh; either resets the walk. Caller holds mu.
func (w *Walk) ensureFreshLocked() {
	refs := w.staleRefs.Swap(false)
	refresh := w.staleRefresh.Swap(false)
	if refs || refresh {
		w.resetLocked()
	}
}

// MarkStale flags that refs moved; never takes mu.
func (w *Walk) MarkStale() { w.staleRefs.Store(true) }

// MarkRefresh flags an explicit graph.refresh; never takes mu.
func (w *Walk) MarkRefresh() { w.staleRefresh.Store(true) }

// dispose stops the log session (killing its git log); Conn calls it before releasing the repo ref.
func (w *Walk) dispose() {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.disposed = true
	if w.log != nil {
		w.log.Close()
	}
	if w.searchCancel != nil {
		w.searchCancel()
		w.searchCancel = nil
	}
}

// Spec returns a copy of this walk's WalkSpec, the rev set gitsearch.Scan runs against.
func (w *Walk) Spec() porcelain.WalkSpec {
	w.mu.Lock()
	defer w.mu.Unlock()
	return w.spec
}

func (w *Walk) Status(ctx context.Context) (loaded, remaining int, exhausted bool, err error) {
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.disposed {
		return 0, 0, false, ErrRepoNotHeld
	}
	w.ensureFreshLocked()
	remaining, err = w.log.Remaining(ctx)
	if err != nil {
		return 0, 0, false, err
	}
	w.lastRemaining = remaining
	return w.store.RowCount(), remaining, w.log.Exhausted(), nil
}

// ReadPage reads up to `pages` pages into the store (graph.loadMore); started is false only when
// already exhausted.
func (w *Walk) ReadPage(ctx context.Context, pages int) (started bool, err error) {
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.disposed {
		return false, ErrRepoNotHeld
	}
	w.ensureFreshLocked()
	w.keepRows = 0
	if w.log.Exhausted() {
		return false, nil
	}
	if pages <= 0 {
		pages = 1
	}
	for i := 0; i < pages && !w.log.Exhausted(); i++ {
		if _, err := w.readPageLocked(ctx); err != nil {
			return true, err
		}
	}
	return true, nil
}

// readPageLocked reads one page, retrying once if the reclaimed session's resume found refs moved.
func (w *Walk) readPageLocked(ctx context.Context) (appended int, err error) {
	for attempt := 0; attempt < 2; attempt++ {
		outcome, rerr := w.log.ReadPage(ctx, func(cr porcelain.CommitRecord) {
			w.store.Append(cr)
		})
		if rerr != nil {
			// Reset only on a permanent log failure (Failed): a cancel or transient failure keeps
			// the store, while a split or parse error desyncs readCount.
			if w.log.Failed() {
				w.resetLocked()
			}
			return 0, rerr
		}
		if outcome.Stale {
			w.resetLocked()
			continue
		}
		return outcome.Appended, nil
	}
	return 0, fmt.Errorf("gitsession: walk: refs kept moving across a reclaimed resume")
}

// readFirstPagesLocked reads pages until the store holds keepRows again. Caller holds mu.
func (w *Walk) readFirstPagesLocked(ctx context.Context, keepRows int) error {
	for first := true; first || (w.store.RowCount() < keepRows && !w.log.Exhausted()); first = false {
		if _, err := w.readPageLocked(ctx); err != nil {
			return err
		}
	}
	return nil
}

// Stream replays cached rows, reads a git page only if none remain, and emits under mu: a stalled
// emit blocks the repository's graph.* calls.
func (w *Walk) Stream(ctx context.Context, resumeThroughRow *int, chunkRows int, emit func(StreamChunk) error) error {
	w.mu.Lock()
	defer w.mu.Unlock()
	if w.disposed {
		return ErrRepoNotHeld
	}
	w.ensureFreshLocked()
	keepRows := w.keepRows
	w.keepRows = 0

	if chunkRows <= 0 {
		chunkRows = 500
	}

	cachedThrough := w.store.RowCount()
	cursor := 0
	if resumeThroughRow != nil {
		cursor = *resumeThroughRow
		if cursor < 0 {
			cursor = 0
		}
		if cursor > cachedThrough {
			cursor = cachedThrough
		}
	}
	dictBase, ok := w.marks[cursor]
	if !ok {
		cursor = 0
		dictBase = 0
	}

	// emitRange derives the wire's Exhausted flag from w.log.Exhausted() where every chunk is
	// built; `last` is only the chunk's position.
	emitRange := func(from, to int, source string, last bool) error {
		packed := w.store.PackSlice(from, to, dictBase)
		remaining, err := w.log.Remaining(ctx)
		if err != nil {
			return err
		}
		w.lastRemaining = remaining
		chunk := StreamChunk{
			Seq: w.nextSeq, From: from, To: to, Source: source,
			Remaining: remaining, Exhausted: last && w.log.Exhausted(), Packed: packed,
		}
		w.nextSeq++
		if err := emit(chunk); err != nil {
			return err
		}
		dictBase += len(packed.Dictionary)
		w.marks[to] = dictBase
		return nil
	}

	for cursor < cachedThrough {
		to := cursor + chunkRows
		if to > cachedThrough {
			to = cachedThrough
		}
		// A non-empty replay is never followed by a git read (`cachedThrough > 0`), so its last
		// chunk is terminal.
		if err := emitRange(cursor, to, "cache", to == cachedThrough); err != nil {
			return err
		}
		cursor = to
	}

	if w.log.Exhausted() {
		return nil
	}

	// A page is read only on the first stream (cachedThrough == 0); later pages are explicit
	// loadMore.
	if cachedThrough > 0 {
		return nil
	}
	if err := w.readFirstPagesLocked(ctx, keepRows); err != nil {
		return err
	}
	if newTotal := w.store.RowCount(); cursor < newTotal {
		for cursor < newTotal {
			to := cursor + chunkRows
			if to > newTotal {
				to = newTotal
			}
			if err := emitRange(cursor, to, "git", to == newTotal); err != nil {
				return err
			}
			cursor = to
		}
	}
	// A zero-chunk re-stream emits nothing, so the client closes it (graph.status); an empty
	// terminal chunk would collide with packedStream.ts's from === 0 restart rule.
	return nil
}
