package ade

import (
	"context"
	"errors"
	"io/fs"
	"log/slog"
	"maps"
	"path/filepath"
	"slices"
	"sort"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/fileservice"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpath"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
)

// While an agent holds a Space grant, the task folder is watched and each save applies as the agent
// whose tool window is open, else one with no hook signal; when several fit, as an agent with no
// session. A save outside every window is not applied: state.yaml fileErrors names it. Attribution
// is a label, so no save is dropped silently. Where events are missing (unwatched folder, rescan,
// step finish), listings compared with the last handled one find the saves.
//
// The files only Kira writes (README.md, state.yaml) have no writer: any change, whoever
// made it, is put back to Kira's last version.

const (
	taskWatchQuiet   = 300 * time.Millisecond
	taskWatchMaxWait = 2 * time.Second
	taskWatchEvents  = "ade task watch"
	taskWatchDepth   = 2
	taskFlushTimeout = 2 * time.Second
)

var watchedTopDirs = map[string]bool{"notes": true, "handovers": true, "proofs": true}

type callerRef struct {
	call agentmcp.SpaceCall
	n    int
}

// attribution is who a queued save applies as; outside means nobody.
type attribution struct {
	call    agentmcp.SpaceCall
	outside bool
}

// stamp is what a listing says about a file.
type stamp struct {
	size    int64
	version store.Version
	refused string
}

type taskWatch struct {
	b      *TaskBoard
	taskID string
	root   string
	nroot  string // root, Clean and NFC: the spelling fswatch reports paths in
	// closeSrc ends the event source: the folder watcher, or the follow of a host folder.
	closeSrc func() error
	deb      *fileservice.Debouncer

	mu      sync.Mutex
	callers map[string]*callerRef
	paths   map[string]attribution // slash paths relative to root since the last pass
	kira    map[string]bool        // Kira-owned files to check since the last pass
	stopped bool
	watched bool // the event source runs
	done    chan struct{}

	// pass spans take plus run, so a flush waits for a pass in flight. Order: pass, then taskMu.
	pass sync.Mutex
	// seen is the last handled listing, nil before the first good one (pass held).
	seen map[string]stamp
	// startCheck are baseline paths to report when unapplied (pass held).
	startCheck []string
}

func spaceCallOf(g agentmcp.Grant) agentmcp.SpaceCall {
	return agentmcp.SpaceCall{TaskID: g.TaskID, RunID: g.RunID, StepID: g.StepID, SessionID: g.SessionID, Role: g.Role}
}

func callerKey(c agentmcp.SpaceCall) string { return cmpNonEmpty(c.SessionID, c.RunID) }

// registerSpaceGrant registers an agent grant and, for a Space grant on a task, watches the task
// folder until release.
func (b *TaskBoard) registerSpaceGrant(g agentmcp.Grant) (string, func(), error) {
	cfg, release, err := b.agent.Register(g)
	if err != nil {
		return cfg, release, err
	}
	return cfg, b.spaceRelease(g, release), nil
}

// spaceRelease makes release also end the task folder tracking of a Space grant.
func (b *TaskBoard) spaceRelease(g agentmcp.Grant, release func()) func() {
	if !g.Space || g.TaskID == "" || b.files == nil {
		return release
	}
	call := spaceCallOf(g)
	b.watchTask(call)
	return func() {
		b.unwatchTask(call)
		release()
	}
}

func (b *TaskBoard) watchTask(call agentmcp.SpaceCall) {
	b.watchMu.Lock()
	defer b.watchMu.Unlock()
	tw := b.watches[call.TaskID]
	switch {
	case tw == nil:
		tw = b.newTaskWatch(call.TaskID)
		if b.watches == nil {
			b.watches = map[string]*taskWatch{}
		}
		b.watches[call.TaskID] = tw
	case !tw.hasEvents():
		tw.restart()
	}
	tw.mu.Lock()
	ref := tw.callers[callerKey(call)]
	if ref == nil {
		ref = &callerRef{call: call}
		tw.callers[callerKey(call)] = ref
	}
	ref.n++
	tw.mu.Unlock()
}

func (b *TaskBoard) newTaskWatch(taskID string) *taskWatch {
	tw := &taskWatch{b: b, taskID: taskID, callers: map[string]*callerRef{}, paths: map[string]attribution{}, kira: map[string]bool{}}
	tw.deb = fileservice.NewDebouncer(taskWatchQuiet, taskWatchMaxWait, tw.fire)
	st, err := b.files.open(taskID)
	if err == nil {
		// A host folder takes its baseline while following; a local one before events start.
		if _, ok := st.(store.Rooted); ok {
			tw.baseline(withoutHostStart(b.ctx))
		}
		err = tw.start(st)
	}
	if err != nil {
		tw.warnNoEvents(err)
	}
	// An edit made while nothing watched is put back at the grant.
	tw.queueKiraFiles()
	tw.deb.Schedule()
	return tw
}

func (t *taskWatch) warnNoEvents(err error) {
	slog.Warn("task folder not watched; edits apply at step finish and turn end", "scope", "ade", "task", t.taskID, "err", err)
}

func (t *taskWatch) hasEvents() bool {
	t.mu.Lock()
	defer t.mu.Unlock()
	return t.watched
}

func (t *taskWatch) setEvents(on bool) {
	t.mu.Lock()
	t.watched = on
	t.mu.Unlock()
}

// start runs the event source of st.
func (t *taskWatch) start(st store.Store) error {
	if r, ok := st.(store.Rooted); ok {
		return t.startLocal(r.Root())
	}
	if f, ok := st.(store.Follower); ok {
		t.followHost(f)
		return nil
	}
	return errors.New("task folder cannot be watched")
}

// restart starts the event source again and finds what was saved without it.
func (t *taskWatch) restart() {
	st, err := t.b.files.open(t.taskID)
	if err == nil {
		if t.closeSrc != nil {
			_ = t.closeSrc()
		}
		err = t.start(st)
	}
	if err != nil {
		t.warnNoEvents(err)
	}
	t.b.goTracked(func() {
		t.pass.Lock()
		defer t.pass.Unlock()
		t.scan(withoutHostStart(t.b.ctx), t.unknown())
		t.deb.Schedule()
	})
}

// startLocal watches a folder on this machine.
func (t *taskWatch) startLocal(root string) error {
	if root == "" {
		return errors.New("no task folder")
	}
	t.root, t.nroot = root, gitpath.CleanNFC(root)
	watch := t.b.deps.WatchFolder
	if watch == nil {
		watch = fileservice.Host().Watch
	}
	w, err := watch(fileservice.WatchOptions{Names: []string{root}, MaxDepth: taskWatchDepth, SkipDir: t.skipDir})
	if err != nil {
		return err
	}
	t.closeSrc = w.Close
	done := make(chan struct{})
	t.done = done
	t.setEvents(true)
	go func() {
		defer close(done)
		defer t.setEvents(false)
		for ev := range w.Events() {
			t.handle(ev)
		}
	}()
	return nil
}

// followHost follows the task folder in a host: the runner's watch, or its listing when it cannot
// watch, and the offline copy stays current under it.
func (t *taskWatch) followHost(f store.Follower) {
	ctx, cancel := context.WithCancel(t.b.ctx)
	t.closeSrc = func() error { cancel(); return nil }
	done := make(chan struct{})
	t.done = done
	t.setEvents(true)
	go func() {
		defer close(done)
		defer t.setEvents(false)
		t.pass.Lock()
		if t.seen == nil {
			t.baseline(withoutHostStart(ctx))
			t.deb.Schedule()
		}
		t.pass.Unlock()
		if err := f.Follow(ctx, taskWatchDepth+1, func(ch store.Change) { t.handleChange(ctx, f, ch) }); err != nil && ctx.Err() == nil {
			t.warnNoEvents(err)
		}
	}()
}

// handleChange takes a batch of a host folder's changes like handle takes a local event.
func (t *taskWatch) handleChange(ctx context.Context, f store.Store, ch store.Change) {
	if ch.Rescan {
		t.rescan()
		return
	}
	for _, rel := range ch.Paths {
		if !hostPathSeen(rel) {
			continue
		}
		if kiraOwned(rel) { // a folder put in its place is put back too
			t.queue(rel)
			continue
		}
		if info, err := f.Stat(ctx, rel); err == nil && info.Dir {
			t.queueUnder(ctx, f, rel)
			continue
		}
		t.queue(keepTaskFile(rel))
	}
}

// queueUnder queues the files a new or moved folder holds.
func (t *taskWatch) queueUnder(ctx context.Context, f store.Store, dir string) {
	entries, err := f.List(ctx, store.ListOptions{MaxDepth: taskWatchDepth + 1, MaxFiles: taskWatchListCap})
	if err != nil && !errors.Is(err, store.ErrTooManyFiles) {
		slog.Warn(taskWatchEvents, "scope", "ade", "task", t.taskID, "err", err)
		return
	}
	under := dir + "/"
	for _, e := range entries {
		if !e.Dir && e.Refused == "" && strings.HasPrefix(e.Rel, under) {
			t.queue(keepTaskFile(e.Rel))
		}
	}
}

// taskWatchListCap bounds the listing behind a new folder in a host.
const taskWatchListCap = 2000

// hostPathSeen says a path of a host folder is one the local watch would see: a file at the root
// or under a watched top folder.
func hostPathSeen(rel string) bool {
	segs := strings.Split(rel, "/")
	return len(segs) == 1 || watchedTopDirs[segs[0]]
}

func (b *TaskBoard) unwatchTask(call agentmcp.SpaceCall) {
	b.watchMu.Lock()
	tw := b.watches[call.TaskID]
	if tw == nil {
		b.watchMu.Unlock()
		return
	}
	tw.mu.Lock()
	// Read while the leaving agent is still a caller: it may have written what has no event yet.
	writer := tw.writer()
	if ref := tw.callers[callerKey(call)]; ref != nil {
		if ref.n--; ref.n <= 0 {
			delete(tw.callers, callerKey(call))
		}
	}
	left := len(tw.callers)
	tw.mu.Unlock()
	if left > 0 {
		b.watchMu.Unlock()
		return
	}
	delete(b.watches, call.TaskID)
	b.watchWG.Add(1)
	b.watchMu.Unlock()
	// A release can run under the task lock (CloseSession), which the final pass takes: run it
	// aside.
	go func() {
		defer b.watchWG.Done()
		tw.stop(writer)
		b.watchMu.Lock()
		_, again := b.watches[call.TaskID]
		b.watchMu.Unlock()
		if !again {
			b.clearFileErrors(call.TaskID)
		}
	}()
}

func (b *TaskBoard) stopTaskWatches() {
	b.watchMu.Lock()
	all := b.watches
	b.watches = nil
	b.watchMu.Unlock()
	for _, tw := range all {
		tw.stop(tw.currentWriter())
	}
	b.watchWG.Wait()
}

func (t *taskWatch) skipDir(p string) bool {
	rel := t.slashRel(p)
	if rel == "" || !watchedTopDirs[strings.SplitN(rel, "/", 2)[0]] {
		return true
	}
	return hasHiddenSegment(rel)
}

func hasHiddenSegment(rel string) bool {
	for _, seg := range strings.Split(rel, "/") {
		if strings.HasPrefix(seg, ".") {
			return true
		}
	}
	return false
}

func (t *taskWatch) walkFiles(dir string) []string {
	base, err := filepath.Rel(t.root, dir)
	if err != nil {
		return nil
	}
	base = filepath.ToSlash(base)
	if base != "." && t.skipRel(base) {
		return nil
	}
	var files []string
	_ = fileservice.Host().Walk(dir, fileservice.WalkOptions{
		SkipDir: func(rel string) bool {
			if base != "." {
				rel = base + "/" + rel
			}
			return t.skipRel(rel)
		},
	}, func(e fileservice.Entry) error {
		if e.Dir || e.Mode&fs.ModeSymlink != 0 {
			return nil
		}
		rel := e.Name
		if base != "." {
			rel = base + "/" + rel
		}
		files = append(files, rel)
		return nil
	})
	return files
}

func (t *taskWatch) skipRel(rel string) bool {
	segs := strings.Split(rel, "/")
	return strings.HasPrefix(segs[len(segs)-1], ".") || len(segs) > taskWatchDepth || !watchedTopDirs[segs[0]]
}

func (t *taskWatch) slashRel(name string) string {
	rel, err := filepath.Rel(t.nroot, name)
	if err != nil || rel == "." || rel == ".." || strings.HasPrefix(rel, ".."+string(filepath.Separator)) || filepath.IsAbs(rel) {
		return ""
	}
	return filepath.ToSlash(rel)
}

func (t *taskWatch) relOf(name string) string { return keepTaskFile(t.slashRel(name)) }

func keepTaskFile(rel string) string {
	if rel == "" || hasHiddenSegment(rel) {
		return ""
	}
	if taskfiles.Classify(rel).Kind == taskfiles.KindIgnored && taskfiles.ProofFolderHint(rel) == "" {
		return ""
	}
	return rel
}

func kiraOwned(rel string) bool { return taskfiles.Classify(rel).Kind.KiraOwned() }

func (t *taskWatch) queueKiraFiles() {
	t.mu.Lock()
	defer t.mu.Unlock()
	for _, rel := range taskfiles.ReadOnlyFiles {
		t.kira[rel] = true
	}
}

func (t *taskWatch) handle(ev fileservice.Event) {
	if ev.Rescan {
		t.rescan()
		return
	}
	if ev.Op == fileservice.Meta {
		return
	}
	if ev.Op.Has(fileservice.Create) || ev.Op.Has(fileservice.Rename) {
		if rel := t.slashRel(ev.Path); rel != "" && !kiraOwned(rel) {
			dir := filepath.Join(t.root, filepath.FromSlash(rel))
			if fi, err := fileservice.Host().Lstat(dir); ev.Dir || (err == nil && fi.Dir) {
				for _, f := range t.walkFiles(dir) {
					t.queue(keepTaskFile(f))
				}
				return
			}
		}
	}
	t.queue(t.relOf(ev.Path))
}

// rescan finds saves whose events were lost, then pushes the board.
func (t *taskWatch) rescan() {
	t.pass.Lock()
	t.scan(withoutHostStart(t.b.ctx), t.currentWriter())
	t.pass.Unlock()
	t.deb.Schedule()
	t.b.notifyBoardNow(taskChanged(t.taskID))
}

func (t *taskWatch) queue(rel string) {
	if rel == "" {
		return
	}
	t.mu.Lock()
	if t.stopped {
		t.mu.Unlock()
		return
	}
	if kiraOwned(rel) {
		t.kira[rel] = true
	} else {
		// A save outside every window never takes a queued agent save's label.
		next := t.writer()
		if have, ok := t.paths[rel]; !ok || !next.outside || have.outside {
			t.paths[rel] = next
		}
	}
	t.mu.Unlock()
	t.deb.Schedule()
}

// writer is who plausibly wrote a save seen now: the one agent whose tool call is open or just
// ended, else the one with no hook signal; several of either are unknown, none is outside
// (mu held).
func (t *taskWatch) writer() attribution {
	keys := make([]string, 0, len(t.callers))
	for k := range t.callers {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	var silent, active []agentmcp.SpaceCall
	for _, k := range keys {
		ref := t.callers[k]
		known, in := false, false
		if t.b.deps.Tracker != nil {
			known, in = t.b.deps.Tracker.ToolWindow(ref.call.SessionID, toolWindowGrace)
		}
		switch {
		case known && in:
			active = append(active, ref.call)
		case !known:
			silent = append(silent, ref.call)
		}
	}
	fit := active
	if len(fit) == 0 {
		fit = silent
	}
	switch len(fit) {
	case 0:
		return attribution{outside: true}
	case 1:
		return attribution{call: fit[0]}
	}
	return t.unknown()
}

// unknown is an agent with no session.
func (t *taskWatch) unknown() attribution {
	return attribution{call: agentmcp.SpaceCall{TaskID: t.taskID}}
}

// currentWriter is writer for a pass over a listing: without events there is no time to match.
func (t *taskWatch) currentWriter() attribution {
	t.mu.Lock()
	defer t.mu.Unlock()
	if !t.watched {
		return t.unknown()
	}
	return t.writer()
}

// toolWindowGrace covers the file event lag behind a tool call's end.
const toolWindowGrace = 3 * time.Second

// list reads the folder's task files; ok is false on an error or an offline copy.
func (t *taskWatch) list(ctx context.Context) (files map[string]stamp, truncated, ok bool) {
	st, err := t.b.files.openCtx(ctx, t.taskID)
	var entries []store.Entry
	if err == nil {
		entries, err = st.List(ctx, store.ListOptions{MaxDepth: taskfiles.MaxDepth, MaxFiles: taskfiles.MaxFilesPerTask})
	}
	truncated = errors.Is(err, store.ErrTooManyFiles)
	if err != nil && !truncated {
		if !errors.Is(err, context.Canceled) {
			slog.Warn(taskWatchEvents, "scope", "ade", "task", t.taskID, "err", err)
		}
		return nil, false, false
	}
	files = make(map[string]stamp, len(entries))
	for _, e := range entries {
		if e.Stale {
			return nil, false, false
		}
		if !e.Dir && hostPathSeen(e.Rel) && keepTaskFile(e.Rel) != "" && !kiraOwned(e.Rel) {
			files[e.Rel] = stamp{size: e.Size, version: e.Version, refused: e.Refused}
		}
	}
	return files, truncated, true
}

// baseline takes the first listing; what it holds unapplied is only reported (pass held).
func (t *taskWatch) baseline(ctx context.Context) {
	files, _, ok := t.list(ctx)
	if !ok {
		return
	}
	t.seen = files
	for rel := range files {
		t.startCheck = append(t.startCheck, rel)
	}
	sort.Strings(t.startCheck)
}

// scan queues what differs from the last handled listing as who (pass held).
func (t *taskWatch) scan(ctx context.Context, who attribution) {
	t.queueKiraFiles()
	if t.seen == nil {
		t.baseline(ctx)
		return
	}
	files, truncated, ok := t.list(ctx)
	if !ok {
		return
	}
	t.mu.Lock()
	defer t.mu.Unlock()
	add := func(rel string) {
		if _, queued := t.paths[rel]; !queued {
			t.paths[rel] = who
		}
	}
	for rel, s := range files {
		if old, had := t.seen[rel]; !had || old != s {
			add(rel)
		}
	}
	if truncated {
		return
	}
	for rel := range t.seen {
		if _, ok := files[rel]; !ok {
			add(rel)
		}
	}
}

func (t *taskWatch) fire() {
	t.pass.Lock()
	defer t.pass.Unlock()
	t.drain(withoutHostStart(t.b.ctx))
}

// writeBatch is the paths one agent wrote.
type writeBatch struct {
	call agentmcp.SpaceCall
	rels []string
}

func (t *taskWatch) take() (batches []writeBatch, outside []string) {
	t.mu.Lock()
	defer t.mu.Unlock()
	by := map[string]*writeBatch{}
	for p, who := range t.paths {
		if who.outside {
			outside = append(outside, p)
			continue
		}
		k := callerKey(who.call)
		if by[k] == nil {
			by[k] = &writeBatch{call: who.call}
		}
		by[k].rels = append(by[k].rels, p)
	}
	for _, wb := range by {
		sort.Strings(wb.rels)
		batches = append(batches, *wb)
	}
	sort.Slice(batches, func(i, j int) bool { return batches[i].rels[0] < batches[j].rels[0] })
	sort.Strings(outside)
	t.paths = map[string]attribution{}
	return batches, outside
}

// requeue keeps a failed batch for the next save or pass, unless a newer entry is there.
func (t *taskWatch) requeue(rels []string, who attribution) {
	t.mu.Lock()
	defer t.mu.Unlock()
	for _, rel := range rels {
		if _, ok := t.paths[rel]; !ok {
			t.paths[rel] = who
		}
	}
}

// drain applies each queued batch as its writer and reports the outside saves (pass held).
func (t *taskWatch) drain(ctx context.Context) {
	warn := func(err error) {
		if !errors.Is(err, context.Canceled) {
			slog.Warn(taskWatchEvents, "scope", "ade", "task", t.taskID, "err", err)
		}
	}
	t.restoreKira(ctx, warn)
	t.mu.Lock()
	queued := len(t.paths)
	t.mu.Unlock()
	if queued == 0 && len(t.startCheck) == 0 {
		return
	}
	// Stamped before the pass, so a save during it still differs. An unreadable folder keeps the
	// queue: applying would open it and could start a stopped host.
	files, truncated, listed := t.list(ctx)
	if !listed {
		return
	}
	if check := t.startCheck; len(check) > 0 {
		t.startCheck = nil
		if err := t.b.reportUnapplied(ctx, t.taskID, check); err != nil {
			t.startCheck = check
			warn(err)
		}
	}
	batches, outside := t.take()
	handled := func(rels []string) {
		if t.seen == nil {
			return
		}
		for _, rel := range rels {
			if s, ok := files[rel]; ok {
				t.seen[rel] = s
			} else if !truncated {
				delete(t.seen, rel)
			}
		}
	}
	for _, wb := range batches {
		if _, err := t.b.SyncTaskFiles(ctx, wb.call, wb.rels); err != nil {
			t.requeue(wb.rels, attribution{call: wb.call})
			warn(err)
			continue
		}
		handled(wb.rels)
	}
	if len(outside) == 0 {
		return
	}
	if err := t.b.reportUnapplied(ctx, t.taskID, outside); err != nil {
		t.requeue(outside, attribution{outside: true})
		warn(err)
		return
	}
	handled(outside)
}

// restoreKira puts the queued Kira-owned files back; a failed one stays for the next pass (pass
// held).
func (t *taskWatch) restoreKira(ctx context.Context, warn func(error)) {
	t.mu.Lock()
	rels := slices.Sorted(maps.Keys(t.kira))
	clear(t.kira)
	t.mu.Unlock()
	if len(rels) == 0 {
		return
	}
	failed, err := t.b.restoreKiraFiles(ctx, t.taskID, rels)
	if err != nil {
		warn(err)
	}
	t.mu.Lock()
	defer t.mu.Unlock()
	for _, rel := range failed {
		t.kira[rel] = true
	}
}

// flush applies what is queued and what a listing shows unhandled, waiting until ctx ends; the pass
// itself goes on, so nothing queued is lost.
func (t *taskWatch) flush(ctx context.Context) {
	done := make(chan struct{})
	t.b.goTracked(func() {
		defer close(done)
		t.pass.Lock()
		defer t.pass.Unlock()
		t.mu.Lock()
		stopped := t.stopped
		t.mu.Unlock()
		if stopped {
			return
		}
		work := withoutHostStart(t.b.ctx)
		t.drain(work)
		t.scan(work, t.currentWriter())
		t.drain(work)
	})
	select {
	case <-done:
	case <-ctx.Done():
		slog.Warn("ade task watch: flush still running", "scope", "ade", "task", t.taskID)
	}
}

// flushTaskFiles applies the task's pending edits before a reader of the rows runs. Never call it
// with a task mutex held.
func (b *TaskBoard) flushTaskFiles(taskID string, unwatchedOnly bool) {
	b.watchMu.Lock()
	tw := b.watches[taskID]
	b.watchMu.Unlock()
	if tw == nil || (unwatchedOnly && tw.hasEvents()) {
		return
	}
	ctx, cancel := context.WithTimeout(b.ctx, taskFlushTimeout)
	defer cancel()
	tw.flush(ctx)
}

// flushSessionFiles is flushTaskFiles for the task of a session.
func (b *TaskBoard) flushSessionFiles(recordID string, unwatchedOnly bool) {
	if rec, err := b.deps.Sessions.Get(recordID); err == nil && rec != nil && rec.TaskID != "" {
		b.flushTaskFiles(rec.TaskID, unwatchedOnly)
	}
}

// stop ends the watcher; queued edits apply as their writers first. A save whose event was not
// handled shows in a listing and applies as last.
func (t *taskWatch) stop(last attribution) {
	t.mu.Lock()
	t.stopped = true
	watched := t.watched
	t.mu.Unlock()
	t.deb.Stop() // waits for an in-flight pass
	if t.closeSrc != nil {
		_ = t.closeSrc()
	}
	if t.done != nil {
		<-t.done
	}
	t.pass.Lock()
	defer t.pass.Unlock()
	ctx := withoutHostStart(t.b.ctx)
	if !watched {
		last = t.unknown()
	}
	t.scan(ctx, last)
	t.drain(ctx)
}
