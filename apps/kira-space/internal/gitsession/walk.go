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

// StreamChunk is one packed slice of commits plus the envelope metadata graph.stream needs to
// answer with — gitrpc wraps this directly into the wire's chunk shape.
type StreamChunk struct {
	Seq       int
	From, To  int
	Source    string // "git" | "cache"
	Remaining int
	Exhausted bool
	Packed    gitstore.PackedChunk
}

// Walk is SPEC per-connection paging state: one repository's history, walked and cached privately
// for one connection — two windows scrolled to different depths in the same repository is
// precisely the case a single per-repo session (upstream's own shape) never had.
type Walk struct {
	entry    *RepoEntry
	gitPath  string
	spec     porcelain.WalkSpec
	keepRows int // rows to restore on the next first Stream after a reset
	pageSize int // the underlying log session's own page size — fixed at construction (D6)

	// precomputedTotal is a rev-list --count already known for this exact range (from RepoEntry's
	// own range-count slot), threaded into the next resetLocked's logsession.Options and then
	// consumed (nilled) — only the walk's first open (or the open right after a reset) benefits;
	// a later reset recounts rather than reusing a stale number. nil for every graph walk.
	precomputedTotal *int

	mu    sync.Mutex // serialises every operation on this walk, including Stream's own emit
	log   *logsession.Session
	store *gitstore.Store
	// marks maps a boundary row to the dictionary size (interner.Size()) once every chunk up to
	// that row has been packed and sent — a delta keyed by a per-row mark, never a running cursor.
	// Seeded {0: 0}.
	marks         map[int]int
	nextSeq       int
	lastRemaining int

	// staleRefs/staleRefresh are set by the watcher fan-out and graph.refresh respectively, and
	// must never take mu: the subscriber's own goroutine must not block behind a page read.
	// ensureFreshLocked (under mu, at the top of every operation) tests-and-clears both.
	staleRefs    atomic.Bool
	staleRefresh atomic.Bool

	// searchCancel cancels this walk's own in-flight search.run scan, if any — the host-side belt
	// to the client's own abort-on-supersede brace. searchGen distinguishes "my own scan finished,
	// clear the slot" from "a NEWER scan already installed its own cancel here, leave it alone" —
	// see (*Walk).Search's own doc comment for why a plain nil-check is not enough.
	searchCancel context.CancelFunc
	searchGen    uint64

	// disposed is set once by dispose(): a handler that grabbed this *Walk before CloseRepo or a rebuild
	// could otherwise reopen a logsession and spawn a `git log` nothing closes until the 5-minute idle
	// reclaim, after the repo ref is released.
	disposed bool
}

func newWalk(entry *RepoEntry, gitPath string, spec porcelain.WalkSpec, pageSize int, precomputedTotal *int) *Walk {
	w := &Walk{entry: entry, gitPath: gitPath, spec: spec, pageSize: pageSize, precomputedTotal: precomputedTotal}
	w.resetLocked()
	return w
}

// matchesSpec reports whether spec is the same rev-set selection this walk was built with — a
// scope change rebuilds the walk (Conn.Walk's own job), matching it does not.
func (w *Walk) matchesSpec(spec porcelain.WalkSpec) bool {
	if w.spec.Scope != spec.Scope || w.spec.IncludeStash != spec.IncludeStash {
		return false
	}
	// G28 ExcludeStash joins the comparison so flipping kiraSpace.stash.showInGraph re-opens the
	// walk on the next graph.stream rather than silently reusing a walk built under the OLD
	// setting.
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

// resetLocked drops the store, reseeds marks to {0:0} and reopens the log session — upstream's
// own #resetSession minus the stash refresh.
func (w *Walk) resetLocked() {
	if w.disposed {
		return
	}
	if w.log != nil {
		w.log.Close()
	}
	// G23 a walk rebuild (refs moved, an explicit graph.refresh) invalidates any scan already
	// reading the walk's OLD rev set — cancel it rather than let it finish and answer a question
	// that is no longer being asked.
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
	// Consumed: only THIS open uses a count computed before whatever reset triggered it — a later
	// reset (refs moved) recounts rather than reusing a now-stale number.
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

// dispose stops the walk's log session (killing its git log process). Called by Conn before
// releasing the repo ref that backs it.
func (w *Walk) dispose() {
	w.mu.Lock()
	defer w.mu.Unlock()
	w.disposed = true
	if w.log != nil {
		w.log.Close()
	}
	// G23 a disposed walk must not leave an orphaned scan running against a repo ref this
	// connection is about to release.
	if w.searchCancel != nil {
		w.searchCancel()
		w.searchCancel = nil
	}
}

// Spec returns a copy of this walk's own WalkSpec (F14) — gitsession/search.go's own source for
// the rev set gitsearch.Scan runs against, and probe 11's ordering-identity guarantee that a hit
// is always a row this same walk can reveal.
func (w *Walk) Spec() porcelain.WalkSpec {
	w.mu.Lock()
	defer w.mu.Unlock()
	return w.spec
}

// Status is graph.status's own answer.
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

// ReadPage reads up to `pages` pages from git into the store — graph.loadMore's own work. started
// is false only when the walk was already exhausted and nothing was attempted.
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

// readPageLocked reads one page into the store, retrying once against a reset session if the reclaimed
// session's resume found refs moved. Callers do not take outcome.Exhausted: Stream reads w.log.Exhausted()
// directly (trusting a caller flag was the bug).
func (w *Walk) readPageLocked(ctx context.Context) (appended int, err error) {
	for attempt := 0; attempt < 2; attempt++ {
		outcome, rerr := w.log.ReadPage(ctx, func(cr porcelain.CommitRecord) {
			w.store.Append(cr)
		})
		if rerr != nil {
			// Reset the walk only when the log session reports permanent failure (Failed). A client cancel
			// (resumable, readCount exact) or transient failure must keep the loaded store ("rows already
			// read are kept"). A split or parse error desyncs the stream from readCount, so the next
			// attempt opens a fresh session. rerr is surfaced either way.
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

// Stream: ensureFresh, clamp resumeThroughRow to the store, resolve the dictionary base from marks (row
// 0/base 0 when the clamped row has none: marks exist only for rows a previous Stream packed), replay
// [cursor, cachedThrough) as source:"cache" in chunkRows pieces, read one page from git only when nothing
// is cached past the cursor, emit new rows as source:"git". emit runs synchronously under mu for the whole
// call: a stalled emit blocks every graph.* call on this repository until it returns or ctx is done.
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

	// emitRange's fourth parameter is `last` — a fact about this chunk's position in the stream,
	// not a value the caller invents — and the wire's Exhausted flag is derived from the walk's
	// own truth (w.log.Exhausted()) once, here, at the single point every chunk is built.
	// The bug was exactly a caller (the replay loop, below) inventing a literal `false`.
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

	// Upstream's own guard (repoService.ts:1080-1084): a page is read here only on the very first
	// stream for this walk — cachedThrough == 0, nothing cached at all. Every
	// later page is an explicit loadMore; without this a re-open of a non-exhausted walk would
	// silently read a page the caller did not ask for, on top of whatever it already had cached.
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
	// A zero-chunk re-stream emits nothing, so no chunk carries a terminal flag. Closed client-side
	// (graph.status, packages/git-ui GraphViewState#runLoad): an empty terminal chunk would collide with
	// packedStream.ts's from === 0 restart rule.
	return nil
}
