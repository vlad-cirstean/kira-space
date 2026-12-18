package ade

import (
	"context"
	"errors"
	"io/fs"
	"log/slog"
	"path/filepath"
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

// While an agent holds a Space grant, the task folder is watched and saves inside an agent's tool
// window apply as that agent's; others stay external edits for the disk banner. With several grants
// a save goes to the agent whose tool window is open, else to one with no hook signal.

const (
	taskWatchQuiet   = 300 * time.Millisecond
	taskWatchMaxWait = 2 * time.Second
	taskWatchEvents  = "ade task watch"
	taskWatchDepth   = 2
)

var watchedTopDirs = map[string]bool{"notes": true, "handovers": true, "proofs": true}

type callerRef struct {
	call agentmcp.SpaceCall
	n    int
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
	paths   map[string]agentmcp.SpaceCall // slash paths relative to root since the last pass, by writer
	outside int                           // saves seen outside the agent's tool window since the last pass
	stopped bool
	done    chan struct{}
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
	if b.grants == nil {
		b.grants = map[string]int{}
	}
	b.grants[call.TaskID]++
	tw := b.watches[call.TaskID]
	if tw == nil {
		var err error
		if tw, err = b.newTaskWatch(call.TaskID); err != nil {
			slog.Warn(taskWatchEvents, "scope", "ade", "task", call.TaskID, "err", err)
			return // the finish flush still applies the edits
		}
		if b.watches == nil {
			b.watches = map[string]*taskWatch{}
		}
		b.watches[call.TaskID] = tw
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

func (b *TaskBoard) newTaskWatch(taskID string) (*taskWatch, error) {
	st, err := b.files.open(taskID)
	if err != nil {
		return nil, err
	}
	tw := &taskWatch{b: b, taskID: taskID, callers: map[string]*callerRef{}, paths: map[string]agentmcp.SpaceCall{}, done: make(chan struct{})}
	tw.deb = fileservice.NewDebouncer(taskWatchQuiet, taskWatchMaxWait, tw.fire)
	if r, ok := st.(store.Rooted); ok {
		err = tw.startLocal(r.Root())
	} else if f, ok := st.(store.Follower); ok {
		tw.followHost(f)
	} else {
		err = errors.New("task folder cannot be watched")
	}
	if err != nil {
		tw.deb.Stop()
		return nil, err
	}
	return tw, nil
}

// startLocal watches a folder on this machine.
func (t *taskWatch) startLocal(root string) error {
	if root == "" {
		return errors.New("no task folder")
	}
	t.root, t.nroot = root, gitpath.CleanNFC(root)
	w, err := fileservice.Host().Watch(fileservice.WatchOptions{Names: []string{root}, MaxDepth: taskWatchDepth, SkipDir: t.skipDir})
	if err != nil {
		return err
	}
	t.closeSrc = w.Close
	go func() {
		defer close(t.done)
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
	go func() {
		defer close(t.done)
		_ = f.Follow(ctx, taskWatchDepth+1, func(ch store.Change) { t.handleChange(ctx, f, ch) })
	}()
}

// handleChange takes a batch of a host folder's changes like handle takes a local event.
func (t *taskWatch) handleChange(ctx context.Context, f store.Store, ch store.Change) {
	if ch.Rescan {
		t.b.notifyBoardNow(taskChanged(t.taskID))
		return
	}
	for _, rel := range ch.Paths {
		if !hostPathSeen(rel) {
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
	if b.grants[call.TaskID]--; b.grants[call.TaskID] <= 0 {
		delete(b.grants, call.TaskID)
	}
	live := b.grants[call.TaskID]
	tw := b.watches[call.TaskID]
	if tw == nil {
		b.watchMu.Unlock()
		if live == 0 { // never watched: errors of the finish flush still clear
			b.clearFileErrors(call.TaskID)
		}
		return
	}
	tw.mu.Lock()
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
		tw.stop()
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
	idle := b.idle
	b.idle = nil
	b.watchMu.Unlock()
	if idle != nil {
		idle.stop()
	}
	for _, tw := range all {
		tw.stop()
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
	switch rel {
	case taskfiles.ReadmeFile, taskfiles.TaskFile, taskfiles.StateFile: // Kira's own; finish still restores tampering
		return ""
	}
	if taskfiles.Classify(rel).Kind == taskfiles.KindIgnored && taskfiles.ProofFolderHint(rel) == "" {
		return ""
	}
	return rel
}

func (t *taskWatch) handle(ev fileservice.Event) {
	if ev.Rescan {
		// No path pass: a full walk would apply a user's earlier external edit as the agent's.
		t.b.notifyBoardNow(taskChanged(t.taskID))
		return
	}
	if ev.Op == fileservice.Meta {
		return
	}
	if ev.Op.Has(fileservice.Create) || ev.Op.Has(fileservice.Rename) {
		if rel := t.slashRel(ev.Path); rel != "" {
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

func (t *taskWatch) queue(rel string) {
	if rel == "" {
		return
	}
	t.mu.Lock()
	if t.stopped {
		t.mu.Unlock()
		return
	}
	if call, ok := t.writer(); ok {
		t.paths[rel] = call
	} else if _, ok := t.paths[rel]; !ok {
		t.outside++
	}
	t.mu.Unlock()
	t.deb.Schedule()
}

// writer is the live agent that plausibly wrote a save seen now: the one whose tool call is open
// or just ended, else one with no hook signal. Two agents inside a tool window at once leave the
// writer unknown, so the save stays on the disk banner instead of naming a guess. A save outside
// every window is the user's external edit: it stays for the banner, never applies as an agent's
// (mu held).
func (t *taskWatch) writer() (agentmcp.SpaceCall, bool) {
	keys := make([]string, 0, len(t.callers))
	for k := range t.callers {
		keys = append(keys, k)
	}
	sort.Strings(keys)
	var silent, active *agentmcp.SpaceCall
	for _, k := range keys {
		ref := t.callers[k]
		known, in := false, false
		if t.b.deps.Tracker != nil {
			known, in = t.b.deps.Tracker.ToolWindow(ref.call.SessionID, toolWindowGrace)
		}
		switch {
		case known && in:
			if active != nil {
				return agentmcp.SpaceCall{}, false
			}
			active = &ref.call
		case !known && silent == nil:
			silent = &ref.call
		}
	}
	if active != nil {
		return *active, true
	}
	if silent != nil {
		return *silent, true
	}
	return agentmcp.SpaceCall{}, false
}

// toolWindowGrace covers the file event lag behind a tool call's end.
const toolWindowGrace = 3 * time.Second

func (t *taskWatch) fire() {
	batches, outside := t.take()
	if len(batches) == 0 && outside > 0 {
		t.b.notifyBoardNow(taskChanged(t.taskID))
	}
	t.run(batches)
}

// writeBatch is the paths one agent wrote.
type writeBatch struct {
	call agentmcp.SpaceCall
	rels []string
}

func (t *taskWatch) take() (batches []writeBatch, outside int) {
	t.mu.Lock()
	defer t.mu.Unlock()
	by := map[string]*writeBatch{}
	for p, call := range t.paths {
		k := callerKey(call)
		if by[k] == nil {
			by[k] = &writeBatch{call: call}
		}
		by[k].rels = append(by[k].rels, p)
	}
	for _, wb := range by {
		sort.Strings(wb.rels)
		batches = append(batches, *wb)
	}
	sort.Slice(batches, func(i, j int) bool { return batches[i].rels[0] < batches[j].rels[0] })
	t.paths = map[string]agentmcp.SpaceCall{}
	outside, t.outside = t.outside, 0
	return batches, outside
}

// run applies each batch as its writer.
func (t *taskWatch) run(batches []writeBatch) {
	for _, wb := range batches {
		if _, err := t.b.SyncTaskFiles(t.b.ctx, wb.call, wb.rels); err != nil && !errors.Is(err, context.Canceled) {
			slog.Warn(taskWatchEvents, "scope", "ade", "task", t.taskID, "err", err)
		}
	}
}

// stop ends the watcher; queued edits apply as their writers first.
func (t *taskWatch) stop() {
	t.mu.Lock()
	t.stopped = true
	t.mu.Unlock()
	t.deb.Stop() // waits for an in-flight pass
	_ = t.closeSrc()
	<-t.done
	batches, _ := t.take()
	t.run(batches)
}
