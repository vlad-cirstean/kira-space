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

// StreamChunk is one packed slice of commits plus the envelope metadata graph.stream answers with.
type StreamChunk struct {
	Seq       int
	From, To  int
	Source    string // "git" | "cache"
	Remaining int
	Exhausted bool
	Packed    gitstore.PackedChunk
}

// Walk is one connection's paging state: a repository's history walked and cached privately, so two windows
// scrolled to different depths of one repository do not share a session.
type Walk struct {
	entry    *RepoEntry
	gitPath  string
	spec     porcelain.WalkSpec
	keepRows int // rows to restore on the next first Stream after a reset
	pageSize int // log session page size, fixed at construction

	// precomputedTotal is a rev-list --count already known for this range (RepoEntry's range-count slot), consumed by
	// the next resetLocked: only the first open benefits, a later reset recounts. nil for graph walks.
	precomputedTotal *int

	mu    sync.Mutex // serialises every operation on this walk, including Stream's own emit
	log   *logsession.Session
	store *gitstore.Store
	// marks maps a boundary row to the dictionary size (interner.Size()) once every chunk up to it was packed and
	// sent: a delta keyed per row, never a running cursor. Seeded {0: 0}.
	marks         map[int]int
	nextSeq       int
	lastRemaining int

	// staleRefs/staleRefresh are set by the watcher fan-out and graph.refresh and must never take mu (the subscriber
	// must not block behind a page read); ensureFreshLocked tests-and-clears both under mu.
	staleRefs    atomic.Bool
	staleRefresh atomic.Bool

	// searchCancel cancels this walk's in-flight search.run scan, if any. searchGen tells "my scan finished, clear the
	// slot" from "a newer scan installed its cancel here, leave it" (see (*Walk).Search: a nil-check is not enough).
	searchCancel context.CancelFunc
	searchGen    uint64

	// disposed is set once by dispose(): a handler holding this *Walk past CloseRepo or a rebuild would reopen a
	// logsession and spawn a `git log` nothing closes until the 5-minute idle reclaim.
	disposed bool
}

func newWalk(entry *RepoEntry, gitPath string, spec porcelain.WalkSpec, pageSize int, precomputedTotal *int) *Walk {
	w := &Walk{entry: entry, gitPath: gitPath, spec: spec, pageSize: pageSize, precomputedTotal: precomputedTotal}
	w.resetLocked()
	return w
}

// matchesSpec reports whether spec is the rev-set selection this walk was built with (a mismatch rebuilds via Conn.Walk).
func (w *Walk) matchesSpec(spec porcelain.WalkSpec) bool {
	if w.spec.Scope != spec.Scope || w.spec.IncludeStash != spec.IncludeStash {
		return false
	}
	// ExcludeStash joins the comparison so flipping kiraSpace.stash.showInGraph reopens the walk on the next
	// graph.stream instead of reusing one built under the old setting.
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

// resetLocked drops the store, reseeds marks to {0:0} and reopens the log session.
func (w *Walk) resetLocked() {
	if w.disposed {
		return
	}
	if w.log != nil {
		w.log.Close()
	}
	// A rebuild (refs moved, explicit graph.refresh) invalidates any scan reading the old rev set: cancel it rather
	// than answer a question no longer asked.
	if w.searchCancel != nil {
		w.searchCancel()
		w.searchCancel = nil
	}
	// Rows loaded before the reset; the next Stream re-reads that many so a refresh keeps Show more pages.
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

// ensureFreshLocked tests-and-clears staleRefs/staleRefresh; either resets the walk. Caller holds
// mu, at the top of every operation.
func (w *Walk) ensureFreshLocked() {
	refs := w.staleRefs.Swap(false)
	refresh := w.staleRefresh.Swap(false)
	if refs || refresh {
		w.resetLocked()
	}
}

// MarkStale flags that refs moved under this walk — never takes mu.
func (w *Walk) MarkStale() { w.staleRefs.Store(true) }

// MarkRefresh flags an explicit graph.refresh — never takes mu.
func (w *Walk) MarkRefresh() { w.staleRefresh.Store(true) }

// dispose stops the log session (killing its git log); Conn calls it before releasing the repo ref that backs it.
func (w *Walk) dispose() {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.disposed = true
	if w.log != nil {
		w.log.Close()
	}
	// A disposed walk must not leave a scan running against a repo ref this connection is about to release.
	if w.searchCancel != nil {
		w.searchCancel()
		w.searchCancel = nil
	}
}

// Spec returns a copy of this walk's WalkSpec: search.go's source for the rev set gitsearch.Scan runs against,
// so a hit is always a row this walk can reveal.
func (w *Walk) Spec() porcelain.WalkSpec {
	w.mu.Lock()
	defer w.mu.Unlock()
	return w.spec
}

// Status is the graph.status answer.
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

// ReadPage reads up to `pages` pages from git into the store (graph.loadMore). started is false only when the
// walk was already exhausted.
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

// readPageLocked reads one page, retrying once against a reset session if the reclaimed session's resume found
// refs moved. Callers do not take outcome.Exhausted: Stream reads w.log.Exhausted() directly.
func (w *Walk) readPageLocked(ctx context.Context) (appended int, err error) {
	for attempt := 0; attempt < 2; attempt++ {
		outcome, rerr := w.log.ReadPage(ctx, func(cr porcelain.CommitRecord) {
			w.store.Append(cr)
		})
		if rerr != nil {
			// Reset only on a permanent log failure (Failed): a client cancel (resumable, readCount exact) or transient
			// failure keeps the loaded store, while a split or parse error desyncs readCount and the next attempt opens a fresh session.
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

// readFirstPagesLocked reads one page, then more until the store holds keepRows again (the rows a
// reset dropped). Caller holds mu.
func (w *Walk) readFirstPagesLocked(ctx context.Context, keepRows int) error {
	for first := true; first || (w.store.RowCount() < keepRows && !w.log.Exhausted()); first = false {
		if _, err := w.readPageLocked(ctx); err != nil {
			return err
		}
	}
	return nil
}

// Stream: ensureFresh, clamp resumeThroughRow to the store, take the dictionary base from marks (0 when the
// clamped row has none), replay [cursor, cachedThrough) as source:"cache" in chunkRows pieces, read one git
// page only when nothing is cached past the cursor, emit new rows as source:"git". emit runs under mu for
// the whole call: a stalled emit blocks every graph.* call on this repository until it returns or ctx is
// done.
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

	// emitRange derives the wire's Exhausted flag from w.log.Exhausted() once, at the single point every chunk is
	// built; a caller never supplies it (`last` is only the chunk's position).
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
		// A non-empty replay is never followed by a git read (the `cachedThrough > 0` guard), so the last
		// replayed chunk is terminal and w.log.Exhausted() equals what the git loop would say.
		if err := emitRange(cursor, to, "cache", to == cachedThrough); err != nil {
			return err
		}
		cursor = to
	}

	if w.log.Exhausted() {
		return nil
	}

	// Upstream's guard: a page is read here only on the first stream for this walk (cachedThrough == 0). Every later
	// page is an explicit loadMore; otherwise a reopen of a non-exhausted walk would silently read an unrequested page.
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
	// A zero-chunk re-stream emits nothing, so no chunk carries a terminal flag; the client closes it (graph.status,
	// GraphViewState#runLoad), since an empty terminal chunk would collide with packedStream.ts's from === 0 restart rule.
	return nil
}
