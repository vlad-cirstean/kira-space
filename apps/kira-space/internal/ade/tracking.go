package ade

import (
	"context"
	"log/slog"
	"maps"
	"path/filepath"
	"slices"
	"sort"
	"strings"
	"sync"
	"time"

	"github.com/jellydator/ttlcache/v3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// Passive tracking: git state, never the agent's report, moves task rows. Shell tool calls and
// stops only speed the watcher up; the reconcile mechanics live in reconcile.go.

const (
	dirRepoCap = 256
	dirRepoTTL = 30 * time.Second
	// strongWindow is how long after a shell tool ends its task still counts as the author of a
	// change the watcher reports: the watcher's debounce can beat the PostToolUse.
	strongWindow = 10 * time.Second
	// runningMax bounds a shell tool that never reports its end (denied call, killed session):
	// the longest a shell tool runs.
	runningMax = 10 * time.Minute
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

	// since is the board's start: a worktree older than it is never placed, so a restart neither
	// re-attributes nor floods the board.
	since time.Time
	// placed holds each worktree path and branch already decided; unattached are the ones that
	// wait for a click. Both live in memory.
	placed     map[string]bool
	unattached map[string]adewire.UnattachedWorktree
	// seen holds, per memo kind and row, the NUL-joined git state as of its last evaluation, so a
	// pass re-evaluates only a row that moved.
	seen map[seenKind]map[string]string
}

func (t *tracking) init() {
	if t.activity == nil {
		t.placed = map[string]bool{}
		t.unattached = map[string]adewire.UnattachedWorktree{}
		t.seen = map[seenKind]map[string]string{seenBase: {}, seenGone: {}}
		t.activity = map[string]map[string]shellActivity{}
		t.sessions = map[string]map[string]bool{}
		t.dirs = ttlcache.New[string, string](ttlcache.WithCapacity[string, string](dirRepoCap), ttlcache.WithTTL[string, string](dirRepoTTL))
	}
}

// sessionRepoIDs lists the repo ids of the session's shell calls.
func (t *tracking) sessionRepoIDs(recordID string) []string {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.init()
	return slices.Collect(maps.Keys(t.sessions[recordID]))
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
		age := time.Since(a.at)
		if (a.running && age <= runningMax) || age <= strongWindow {
			out = append(out, task)
		}
	}
	return out
}

// endShells marks the session's shell tools as ended: its turn or terminal is over, so none runs.
// stopped also forgets the session's repo set.
func (b *TaskBoard) endShells(recordID string, stopped bool) {
	rec, err := b.deps.Sessions.Get(recordID)
	if err != nil || rec == nil {
		return
	}
	t := &b.passive
	t.mu.Lock()
	defer t.mu.Unlock()
	t.init()
	for repoID := range t.sessions[recordID] {
		if a, ok := t.activity[repoID][rec.TaskID]; ok && a.running {
			t.activity[repoID][rec.TaskID] = shellActivity{at: a.at}
		}
	}
	if stopped {
		delete(t.sessions, recordID)
	}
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
	repo, ok := b.repoOfDirHook(b.ctx, cwd)
	if !ok {
		return
	}
	b.noteShell(repo.ID, rec.TaskID, recordID, !done)
	if done {
		b.scheduleReconcile(repo.ID, "tool")
	}
}

// sessionRepoSet is the repos of the session's shell calls and of the task's named rows.
func (b *TaskBoard) sessionRepoSet(recordID, taskID string) map[string]bool {
	seen := map[string]bool{}
	for _, id := range b.passive.sessionRepoIDs(recordID) {
		seen[id] = true
	}
	if live, err := b.deps.Tasks.BranchesLive(); err == nil {
		for _, row := range live {
			if row.TaskID == taskID && row.Name != "" {
				seen[row.CodeRepoID] = true
			}
		}
	}
	return seen
}

// scheduleSessionRepos schedules the repos of the session's task rows and of its shell calls.
func (b *TaskBoard) scheduleSessionRepos(recordID, trigger string) {
	rec, err := b.deps.Sessions.Get(recordID)
	if err != nil || rec == nil {
		return
	}
	for id := range b.sessionRepoSet(recordID, rec.TaskID) {
		b.scheduleReconcile(id, trigger)
	}
}

// repoOfDirHook is repoOfDir for the hook path, which fires on every shell call.
func (b *TaskBoard) repoOfDirHook(ctx context.Context, dir string) (model.CodeRepo, bool) {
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

// placeKey names one worktree at one branch of one repo.
func placeKey(codeRepoID, path, branch string) string {
	return codeRepoID + "\x00" + path + "\x00" + branch
}

// placeWorktrees decides, once per worktree and branch, who owns a worktree no row owns: the task
// whose folder it is in, the one task running a shell in the repo, or nobody yet. An ambiguous or
// weak case waits as unattached with the candidates; a person's own worktree is left alone.
func (b *TaskBoard) placeWorktrees(ctx context.Context, rec model.CodeRepo, entry *gitsession.RepoEntry, snap *reconSnap) {
	if _, err := snap.inventory(ctx); err != nil {
		return
	}
	live, err := snap.liveRows()
	if err != nil {
		return
	}
	owners := b.worktreeOwners(rec.Name, live, rec.ID)
	present := map[string]string{}
	changed := false
	wts := snap.wts // moved() clears snap.wts mid-loop
	for i, w := range wts {
		if i == 0 || w.Bare || w.Detached || w.Prunable || w.Branch == "" {
			continue
		}
		path, branch := filepath.Clean(w.Path), strings.TrimPrefix(w.Branch, "refs/heads/")
		if _, owned := owners[path]; owned {
			continue
		}
		if _, named := liveRowNamed(live, rec.ID, branch); named {
			continue
		}
		present[path] = branch
		if b.markPlaced(rec.ID, path, branch) {
			continue
		}
		if b.placeOne(ctx, rec, entry, snap, path, branch) {
			changed = true
			snap.moved()
		}
	}
	if b.pruneUnattached(rec.ID, present) {
		changed = true
	}
	b.prunePlaced(rec.ID, wts)
	if changed {
		b.notifyBoard()
	}
}

func heldPlaceKeys(codeRepoID string, wts []porcelain.WorktreeRecord) map[string]bool {
	held := make(map[string]bool, len(wts))
	for _, w := range wts {
		held[placeKey(codeRepoID, filepath.Clean(w.Path), strings.TrimPrefix(w.Branch, "refs/heads/"))] = true
	}
	return held
}

// prunePlaced forgets decisions for worktrees git no longer lists, and shell entries too old to
// count.
func (b *TaskBoard) prunePlaced(codeRepoID string, wts []porcelain.WorktreeRecord) {
	held := heldPlaceKeys(codeRepoID, wts)
	prefix := codeRepoID + "\x00"
	t := &b.passive
	t.mu.Lock()
	defer t.mu.Unlock()
	t.init()
	for key := range t.placed {
		if strings.HasPrefix(key, prefix) && !held[key] {
			delete(t.placed, key)
		}
	}
	for task, a := range t.activity[codeRepoID] {
		if time.Since(a.at) > runningMax {
			delete(t.activity[codeRepoID], task)
		}
	}
}

// markPlaced records the worktree as decided and reports whether it already was, or predates the
// board.
func (b *TaskBoard) markPlaced(codeRepoID, path, branch string) bool {
	t := &b.passive
	t.mu.Lock()
	defer t.mu.Unlock()
	t.init()
	key := placeKey(codeRepoID, path, branch)
	if t.placed[key] {
		return true
	}
	t.placed[key] = true
	info, err := fileservice.Host().Stat(filepath.Join(path, ".git"))
	return err != nil || info.ModTime.Before(t.since)
}

// placeOne applies the placement rules to one new worktree and reports whether rows or the
// unattached list changed.
func (b *TaskBoard) placeOne(ctx context.Context, rec model.CodeRepo, entry *gitsession.RepoEntry, snap *reconSnap, path, branch string) bool {
	if text, _ := b.reservedBranchText(ctx, rec.ID, branch); text != "" || b.mergeTarget(rec.ID, branch) {
		return false
	}
	base := WorktreesBase(b.deps.HomeDir)
	if rel, err := filepath.Rel(base, path); err == nil && rel != ".." && !strings.HasPrefix(rel, ".."+string(filepath.Separator)) {
		parts := strings.Split(rel, string(filepath.Separator))
		if slices.Contains(parts, ".trash") {
			return false
		}
		// Under the worktree root, only a task's own folder is placeable; the rest is Kira's.
		if task, ok := b.liveTask(parts[0]); ok {
			return b.attach(ctx, rec, entry, snap, task, path, branch)
		}
		return false
	}
	strong := b.liveTasks(b.strongTasks(rec.ID))
	switch {
	case len(strong) == 1:
		return b.attach(ctx, rec, entry, snap, strong[0], path, branch)
	case len(strong) > 1:
		return b.addUnattached(rec.ID, path, branch, strong)
	}
	if weak := b.weakTasks(ctx, rec.ID); len(weak) > 0 {
		return b.addUnattached(rec.ID, path, branch, weak)
	}
	return false
}

func (b *TaskBoard) mergeTarget(codeRepoID, branch string) bool {
	hit := false
	b.mergeGrants.Range(func(_, v any) bool {
		if g, ok := v.(mergeGrant); ok && g.repoID == codeRepoID && g.target == branch && b.deps.Now().Before(g.until) {
			hit = true
		}
		return !hit
	})
	return hit
}

func (b *TaskBoard) liveTask(id string) (string, bool) {
	t, err := b.deps.Tasks.GetTask(id)
	if err != nil || t.ArchivedAt != nil {
		return "", false
	}
	return t.ID, true
}

func (b *TaskBoard) liveTasks(ids []string) []string {
	var out []string
	for _, id := range ids {
		if task, ok := b.liveTask(id); ok {
			out = append(out, task)
		}
	}
	sort.Strings(out)
	return out
}

// weakTasks are the tasks with a running session whose cwd is in the repo.
func (b *TaskBoard) weakTasks(ctx context.Context, codeRepoID string) []string {
	running, err := b.deps.Sessions.ListRunningTUI()
	if err != nil {
		return nil
	}
	var ids []string
	for _, s := range running {
		if r, ok := b.repoOfDirHook(ctx, s.Cwd); ok && r.ID == codeRepoID && !slices.Contains(ids, s.TaskID) {
			ids = append(ids, s.TaskID)
		}
	}
	return b.liveTasks(ids)
}

// attach adopts the worktree as a row of the task, with a base read from git: the branch's start
// point, else the closest candidate.
func (b *TaskBoard) attach(ctx context.Context, rec model.CodeRepo, entry *gitsession.RepoEntry, snap *reconSnap, taskID, path, branch string) bool {
	inv, err := snap.inventory(ctx)
	if err != nil {
		return false
	}
	if !worktreePointerSound(entry.Summary.CommonDir, path) {
		slog.Warn("ade: attach worktree: its .git does not point into the repo's worktrees folder", "scope", "ade", "task", taskID, "path", path)
		return false
	}
	from, fromKnown := entry.BranchCreatedFrom(ctx, branch)
	mu := b.taskMu(taskID)
	mu.Lock()
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		mu.Unlock()
		return false
	}
	if err := b.spaceWritable(ctx, tc); err != nil {
		mu.Unlock()
		return b.addUnattached(rec.ID, path, branch, []string{taskID})
	}
	base, known := "", false
	if fromKnown {
		base, known = b.startBase(ctx, entry, inv, from, branch)
	}
	if !known {
		base = b.inferBase(ctx, entry, rec, tc, inv, branch, "")
	}
	sb, fresh, err := b.adoptRow(rec, taskID, b.worktreeDirOf(rec.Name, path), branch, base, true)
	mu.Unlock()
	if err != nil {
		slog.Warn("ade: attach worktree", "scope", "ade", "task", taskID, "path", path, "err", err)
		return false
	}
	if fresh {
		if err := b.startSetup(rec, sb, branch, path); err != nil {
			slog.Warn("ade: attach worktree setup", "scope", "ade", "task", taskID, "path", path, "err", err)
		}
	}
	b.dropUnattached(rec.ID, path)
	return true
}

func (b *TaskBoard) addUnattached(codeRepoID, path, branch string, candidates []string) bool {
	t := &b.passive
	t.mu.Lock()
	defer t.mu.Unlock()
	t.init()
	t.unattached[codeRepoID+"\x00"+path] = adewire.UnattachedWorktree{
		CodeRepoID: codeRepoID, Path: path, Branch: branch, Candidates: candidates, SeenAt: time.Now().UnixMilli(),
	}
	return true
}

func (b *TaskBoard) dropUnattached(codeRepoID, path string) {
	t := &b.passive
	t.mu.Lock()
	defer t.mu.Unlock()
	t.init()
	delete(t.unattached, codeRepoID+"\x00"+path)
}

// worktreeBranches maps a worktree path to the branch checked out there.
type worktreeBranches map[string]string

// pruneUnattached drops entries whose worktree is gone, owned now or on another branch.
func (b *TaskBoard) pruneUnattached(codeRepoID string, present worktreeBranches) bool {
	t := &b.passive
	t.mu.Lock()
	defer t.mu.Unlock()
	t.init()
	changed := false
	for key, u := range t.unattached {
		if u.CodeRepoID == codeRepoID && present[u.Path] != u.Branch {
			delete(t.unattached, key)
			changed = true
		}
	}
	return changed
}

func (b *TaskBoard) unattachedList() []adewire.UnattachedWorktree {
	t := &b.passive
	t.mu.Lock()
	defer t.mu.Unlock()
	out := make([]adewire.UnattachedWorktree, 0, len(t.unattached))
	for _, u := range t.unattached {
		out = append(out, u)
	}
	sort.Slice(out, func(i, j int) bool {
		return out[i].CodeRepoID+out[i].Path < out[j].CodeRepoID+out[j].Path
	})
	return out
}

// AttachWorktree gives an unattached worktree to the task the owner picked. The worktree must
// still be there on its branch with no row owning it.
func (b *TaskBoard) AttachWorktree(ctx context.Context, args adewire.AttachWorktreeArgs) error {
	rec, err := b.deps.CodeRepos.Get(args.CodeRepoID)
	if err != nil || rec == nil {
		return invalid("repo %s is not registered", args.CodeRepoID)
	}
	if _, ok := b.liveTask(args.TaskID); !ok {
		return invalid("task %s is gone or archived", args.TaskID)
	}
	mu := b.reconMus.get(rec.ID)
	mu.Lock()
	defer mu.Unlock()
	entry, err := b.openRepo(ctx, rec.ID)
	if err != nil {
		return err
	}
	snap := &reconSnap{b: b, entry: entry, repoID: rec.ID}
	if _, err := snap.inventory(ctx); err != nil {
		return err
	}
	live, err := snap.liveRows()
	if err != nil {
		return err
	}
	path := filepath.Clean(args.Path)
	branch := ""
	for i, w := range snap.wts {
		if i > 0 && !w.Detached && !w.Bare && w.Branch != "" && filepath.Clean(w.Path) == path {
			branch = strings.TrimPrefix(w.Branch, "refs/heads/")
		}
	}
	if branch == "" {
		return invalid("%s is no longer a worktree with a branch", path)
	}
	if _, owned := b.worktreeOwners(rec.Name, live, rec.ID)[path]; owned {
		return invalid("%s already belongs to a task", path)
	}
	if other, named := liveRowNamed(live, rec.ID, branch); named {
		return invalid("branch %s is already a row of task %s", branch, other.TaskID)
	}
	if !b.attach(ctx, *rec, entry, snap, args.TaskID, path, branch) {
		return invalid("%s could not be added to the task", path)
	}
	b.notifyBoard()
	return nil
}
