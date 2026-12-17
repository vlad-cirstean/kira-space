package ade

import (
	"context"
	"sync"
	"time"

	"github.com/jellydator/ttlcache/v3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Passive tracking: git state, never the agent's report, moves task rows. Shell tool calls and
// stops only speed the watcher up; the reconcile mechanics live in reconcile.go.

const (
	dirRepoCap = 256
	dirRepoTTL = 30 * time.Second
	// strongWindow is how long after a shell tool ends its task still counts as the author of a
	// change the watcher reports: the watcher's debounce can beat the PostToolUse.
	strongWindow = 10 * time.Second
)

// shellActivity is a task's last shell tool use in a repo.
type shellActivity struct {
	running bool
	at      time.Time
}

// tracking is the board's passive tracking state.
type tracking struct {
	mu       sync.Mutex
	activity map[string]map[string]shellActivity // code repo id -> task id
	sessions map[string]map[string]bool          // record id -> code repo ids its shell touched
	dirs     *ttlcache.Cache[string, string]     // evaluated dir -> code repo id, hook path only
}

func (t *tracking) init() {
	if t.activity == nil {
		t.activity = map[string]map[string]shellActivity{}
		t.sessions = map[string]map[string]bool{}
		t.dirs = ttlcache.New[string, string](ttlcache.WithCapacity[string, string](dirRepoCap), ttlcache.WithTTL[string, string](dirRepoTTL))
	}
}

func (b *TaskBoard) noteShell(codeRepoID, taskID, recordID string, running bool) {
	t := &b.passive
	t.mu.Lock()
	defer t.mu.Unlock()
	t.init()
	if t.activity[codeRepoID] == nil {
		t.activity[codeRepoID] = map[string]shellActivity{}
	}
	t.activity[codeRepoID][taskID] = shellActivity{running: running, at: time.Now()}
	if t.sessions[recordID] == nil {
		t.sessions[recordID] = map[string]bool{}
	}
	t.sessions[recordID][codeRepoID] = true
}

// strongTasks are the tasks with a shell tool running in the repo, or ended within strongWindow.
func (b *TaskBoard) strongTasks(codeRepoID string) []string {
	t := &b.passive
	t.mu.Lock()
	defer t.mu.Unlock()
	var out []string
	for task, a := range t.activity[codeRepoID] {
		if a.running || time.Since(a.at) <= strongWindow {
			out = append(out, task)
		}
	}
	return out
}

// OnShell is Tracker.OnShell's target: the session's shell tool started or ended in cwd.
func (b *TaskBoard) OnShell(recordID, cwd string, done bool) {
	if !b.track() {
		return
	}
	defer b.untrack()
	rec, err := b.deps.Sessions.Get(recordID)
	if err != nil || rec == nil {
		return
	}
	if cwd == "" {
		cwd = rec.Cwd
	}
	repo, ok := b.repoOfDirCached(b.ctx, cwd)
	if !ok {
		return
	}
	b.noteShell(repo.ID, rec.TaskID, recordID, !done)
	if done {
		b.scheduleReconcile(repo.ID, "tool")
	}
}

// scheduleSessionRepos schedules the repos of the session's task rows and of its shell calls.
func (b *TaskBoard) scheduleSessionRepos(recordID, trigger string) {
	rec, err := b.deps.Sessions.Get(recordID)
	if err != nil || rec == nil {
		return
	}
	seen := map[string]bool{}
	t := &b.passive
	t.mu.Lock()
	t.init()
	for id := range t.sessions[recordID] {
		seen[id] = true
	}
	t.mu.Unlock()
	if live, err := b.deps.Tasks.BranchesLive(); err == nil {
		for _, row := range live {
			if row.TaskID == rec.TaskID && row.Name != "" {
				seen[row.CodeRepoID] = true
			}
		}
	}
	for id := range seen {
		b.scheduleReconcile(id, trigger)
	}
}

// repoOfDirCached is repoOfDir for the hook path, which fires on every shell call.
func (b *TaskBoard) repoOfDirCached(ctx context.Context, dir string) (model.CodeRepo, bool) {
	if dir == "" {
		return model.CodeRepo{}, false
	}
	dir = evalDir(dir)
	recs, err := b.deps.CodeRepos.List()
	if err != nil {
		return model.CodeRepo{}, false
	}
	t := &b.passive
	t.mu.Lock()
	t.init()
	it := t.dirs.Get(dir)
	t.mu.Unlock()
	if it != nil {
		for _, r := range recs {
			if r.ID == it.Value() {
				return r, true
			}
		}
	}
	rec, ok := b.repoOfDir(ctx, dir, recs)
	if ok {
		t.mu.Lock()
		t.dirs.Set(dir, rec.ID, ttlcache.DefaultTTL)
		t.mu.Unlock()
	}
	return rec, ok
}
