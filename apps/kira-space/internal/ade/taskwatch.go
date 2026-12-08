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
)

// While an agent holds a Space grant, the task folder is watched and saved edits apply as that
// agent's; several grants: board push only.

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
	w      *fileservice.Watcher
	deb    *fileservice.Debouncer

	mu      sync.Mutex
	callers map[string]*callerRef
	paths   map[string]struct{} // slash paths relative to root since the last pass
	stopped bool
	done    chan struct{}
}

func spaceCallOf(g agentmcp.Grant) agentmcp.SpaceCall {
	return agentmcp.SpaceCall{TaskID: g.TaskID, RunID: g.RunID, StepID: g.StepID, SessionID: g.SessionID, Orchestrator: g.Orchestrator}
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
	root, err := b.TaskFolder(taskID)
	if err != nil || root == "" {
		return nil, errors.Join(err, errors.New("no task folder"))
	}
	tw := &taskWatch{b: b, taskID: taskID, root: root, nroot: gitpath.CleanNFC(root), callers: map[string]*callerRef{}, paths: map[string]struct{}{}, done: make(chan struct{})}
	w, err := fileservice.Host().Watch(fileservice.WatchOptions{Names: []string{root}, MaxDepth: taskWatchDepth, SkipDir: tw.skipDir})
	if err != nil {
		return nil, err
	}
	tw.w = w
	tw.deb = fileservice.NewDebouncer(taskWatchQuiet, taskWatchMaxWait, tw.fire)
	go tw.loop()
	return tw, nil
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
		tw.stop(&call)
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
		tw.stop(nil)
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

func (t *taskWatch) loop() {
	defer close(t.done)
	for ev := range t.w.Events() {
		t.handle(ev)
	}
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
	t.paths[rel] = struct{}{}
	t.mu.Unlock()
	t.deb.Schedule()
}

func (t *taskWatch) fire() {
	rels, call, one := t.take()
	t.run(rels, call, one)
}

func (t *taskWatch) take() (rels []string, call agentmcp.SpaceCall, one bool) {
	t.mu.Lock()
	defer t.mu.Unlock()
	rels = make([]string, 0, len(t.paths))
	for p := range t.paths {
		rels = append(rels, p)
	}
	sort.Strings(rels)
	t.paths = map[string]struct{}{}
	if len(t.callers) == 1 {
		for _, ref := range t.callers {
			call, one = ref.call, true
		}
	}
	return rels, call, one
}

// run applies the paths as the one live caller; with none or several callers the edits wait for the
// finish flush.
func (t *taskWatch) run(rels []string, call agentmcp.SpaceCall, one bool) {
	if len(rels) == 0 {
		return
	}
	if !one {
		t.b.notifyBoardNow(taskChanged(t.taskID))
		return
	}
	if _, err := t.b.SyncTaskFiles(t.b.ctx, call, rels); err != nil && !errors.Is(err, context.Canceled) {
		slog.Warn(taskWatchEvents, "scope", "ade", "task", t.taskID, "err", err)
	}
}

// stop ends the watcher; with last set, queued edits apply as that caller first.
func (t *taskWatch) stop(last *agentmcp.SpaceCall) {
	t.mu.Lock()
	t.stopped = true
	t.mu.Unlock()
	t.deb.Stop() // waits for an in-flight pass
	_ = t.w.Close()
	<-t.done
	if last == nil {
		return
	}
	t.mu.Lock()
	rels := make([]string, 0, len(t.paths))
	for p := range t.paths {
		rels = append(rels, p)
	}
	t.paths = map[string]struct{}{}
	t.mu.Unlock()
	sort.Strings(rels)
	t.run(rels, *last, true)
}
