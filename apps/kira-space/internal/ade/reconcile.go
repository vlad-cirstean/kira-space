package ade

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"path/filepath"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/ids"
)

// reconcile.go: the task rows follow what git did in their folders. An agent (or the user) switches,
// renames or removes a branch with plain git; the row keeps its worktree folder and moves its name.
// Reconcile only reads git and writes SQLite, so it never loops with the repo watcher.

const (
	opAgentReconcile  = "agentReconcile"
	reconcileDebounce = 700 * time.Millisecond
)

// gitHint is what an exec git call tells reconcile: which command just ran for which task.
type gitHint struct {
	cmd    execcmd.GitCmd
	taskID string
	dir    string
	nick   string
	// stopped says the command was stopped or timed out, so git may not have finished it.
	stopped bool
}

// reconSched debounces the unhinted pass per repo.
type reconSched struct {
	mu     sync.Mutex
	timers map[string]*time.Timer
}

func (s *reconSched) schedule(id string, fn func()) {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.timers == nil {
		s.timers = map[string]*time.Timer{}
	}
	if t := s.timers[id]; t != nil {
		t.Stop()
	}
	s.timers[id] = time.AfterFunc(reconcileDebounce, fn)
}

func (s *reconSched) stop() {
	s.mu.Lock()
	defer s.mu.Unlock()
	for _, t := range s.timers {
		t.Stop()
	}
	s.timers = nil
}

// reconcileSoon schedules an unhinted pass for the repo; a burst of ref moves makes one.
func (b *TaskBoard) reconcileSoon(codeRepoID string) {
	b.recon.schedule(codeRepoID, func() {
		b.runTracked(func() { b.reconcileRepoID(b.ctx, codeRepoID, nil) }) // b.ctx carries the ade origin for the op log
	})
}

// reconcileAllSoon schedules a pass for every repo a live task uses (app start).
func (b *TaskBoard) reconcileAllSoon() {
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return
	}
	repoIDs, _ := branchesByRepo(live)
	for _, id := range repoIDs {
		b.reconcileSoon(id)
	}
}

func (b *TaskBoard) reconcileRepoID(ctx context.Context, codeRepoID string, h *gitHint) []string {
	rec, err := b.deps.CodeRepos.Get(codeRepoID)
	if err != nil || rec == nil {
		return nil
	}
	return b.reconcileRepo(ctx, *rec, h)
}

// reconcileTask runs the unhinted pass on every repo of the task before its state is shown or a run starts.
func (b *TaskBoard) reconcileTask(ctx context.Context, taskID string) {
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return
	}
	seen := map[string]bool{}
	for _, br := range tc.branches {
		if br.Name != "" && !seen[br.CodeRepoID] {
			seen[br.CodeRepoID] = true
			b.reconcileRepoID(ctx, br.CodeRepoID, nil)
		}
	}
}

func (b *TaskBoard) reconcileAfterGit(ctx context.Context, p *gitPlanned, stopped bool) []string {
	return b.reconcileRepo(ctx, p.rec, &gitHint{cmd: p.cmd, taskID: p.tc.task.ID, dir: p.dir, nick: p.nick, stopped: stopped})
}

// reconcileRepo adopts the worktree a hinted `worktree add` made, then moves every row whose folder git
// left on another branch. It returns what happened to the hinted task's rows, for the agent.
func (b *TaskBoard) reconcileRepo(ctx context.Context, rec model.CodeRepo, h *gitHint) (notes []string) {
	entry, err := b.openRepo(ctx, rec.ID)
	if err != nil {
		return nil
	}
	if h != nil && h.cmd.Op == execcmd.GitWorktreeAdd {
		if inv, err := b.lockedInventory(ctx, entry, rec.ID); err == nil {
			notes = append(notes, b.adoptWorktree(ctx, rec, h, entry, inv)...)
		}
	}
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return notes
	}
	for _, row := range live {
		if row.CodeRepoID != rec.ID || row.Name == "" || row.Kind != model.AdeBranchKindMine || !ids.Is(ids.Worktree, row.WorktreeDir) {
			continue
		}
		note := b.reconcileRow(ctx, rec, row, h)
		if note != "" && h != nil && row.TaskID == h.taskID {
			notes = append(notes, note)
		}
	}
	return notes
}

func (b *TaskBoard) setupRunning(rowID string) bool {
	b.runMu.Lock()
	defer b.runMu.Unlock()
	_, ok := b.setupLive[rowID]
	return ok
}

// reconcileBusy is true while Kira Space itself writes the row's folder: a rebase or a prepare script.
func (b *TaskBoard) reconcileBusy(row model.AdeTaskBranch) bool {
	if r, err := b.deps.Tasks.RunningRebaseOn(row.ID); err != nil || r != nil {
		return true
	}
	return b.setupRunning(row.ID)
}

// lockedInventory reads the inventory under the repo lock, so a git command mid-update is never read half done.
// Callers hold no repo lock; the task lock may be held (that order is the board's everywhere).
func (b *TaskBoard) lockedInventory(ctx context.Context, entry *gitsession.RepoEntry, repoID string) ([]porcelain.InventoryRef, error) {
	mu := b.repoMutex(repoID)
	mu.Lock()
	defer mu.Unlock()
	return entry.BranchInventory(ctx)
}

// reconcileRow applies reconcile rules 2, 3 and 5 to one row under its task lock and returns the note.
func (b *TaskBoard) reconcileRow(ctx context.Context, rec model.CodeRepo, row model.AdeTaskBranch, h *gitHint) string {
	mu := b.taskMu(row.TaskID)
	mu.Lock()
	defer mu.Unlock()
	fresh, err := b.deps.Tasks.GetBranch(row.ID)
	if err != nil || fresh.ArchivedAt != nil || fresh.Name == "" || b.reconcileBusy(fresh) {
		return ""
	}
	row = fresh
	if b.checkNotArchiving(row.TaskID) != nil {
		return ""
	}
	entry, err := b.openRepo(ctx, rec.ID)
	if err != nil {
		return ""
	}
	inv, err := b.lockedInventory(ctx, entry, rec.ID)
	if err != nil {
		return ""
	}
	own := b.ownWorktreePath(rec.Name, row)
	if _, statErr := fileservice.Host().Lstat(own); statErr != nil {
		return b.reconcileGone(ctx, rec, row, inv, h)
	}
	head := headIn(inv, own)
	if head == "" || head == row.Name {
		return ""
	}
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return ""
	}
	if text, _ := b.reservedBranchText(ctx, rec.ID, head); text != "" {
		return ""
	}
	if other, ok := liveRowNamed(live, rec.ID, head); ok && other.ID != row.ID {
		return ""
	}
	_, oldExists := localBranch(inv, row.Name)
	from := row.Name
	op := b.startAgentOp(ctx, opAgentReconcile, row.TaskID, from+" to "+head)
	var verb string
	switch {
	case oldExists:
		err, verb = b.deps.Tasks.ChangeBranch(row.ID, from, head), "switched to"
	default:
		_, err = b.deps.Tasks.RenameBranch(row.ID, from, head)
		verb = "renamed to"
	}
	if err != nil {
		if !errors.Is(err, repos.ErrBranchNameTaken) {
			slog.Warn("ade: reconcile branch row", "scope", "ade", "branch", row.ID, "err", err)
		}
		op.Finish(oplog.StatusError, err.Error())
		return ""
	}
	if err := b.deps.Tasks.SetBranchChangeRequests([]string{row.ID}, nil); err != nil {
		slog.Warn("ade: reconcile clear change request", "scope", "ade", "branch", row.ID, "err", err)
	}
	if !oldExists {
		if tc, err := b.loadTaskCtx(row.TaskID); err == nil {
			oldURL, _ := entry.BranchURL(ctx, from)
			b.followTaskLink(ctx, tc, entry, oldURL, head)
		}
	}
	op.Finish(oplog.StatusOK, "")
	b.repoMoved(rec.ID)
	b.notifyBoard()
	return fmt.Sprintf("the task row of %s %s %s (worktree %s)", from, verb, head, own)
}

// reconcileGone handles a row whose own folder is gone. With a hint from this task's own git call
// (worktree remove, branch -D) and the branch gone, the row leaves the task; an external removal keeps
// the row, which the board flags as missing.
func (b *TaskBoard) reconcileGone(ctx context.Context, rec model.CodeRepo, row model.AdeTaskBranch, inv []porcelain.InventoryRef, h *gitHint) string {
	if h == nil || h.taskID != row.TaskID || (h.cmd.Op != execcmd.GitWorktreeRm && h.cmd.Op != execcmd.GitBranchDelete) {
		return ""
	}
	if branchExists(inv, row.Name) {
		return ""
	}
	tc, err := b.loadTaskCtx(row.TaskID)
	if err != nil {
		return ""
	}
	var draft *model.AdeTaskBranch
	if !hasOtherRow(tc, row) {
		draft = &model.AdeTaskBranch{
			ID: ids.NewID(), TaskID: row.TaskID, CodeRepoID: row.CodeRepoID, Kind: ownKind(row.Kind), AddedAt: b.deps.Now().UnixMilli(),
			Base: row.Base, BaseBranchID: row.BaseBranchID, QueuedAfter: row.QueuedAfter,
		}
	}
	if err := b.deps.Tasks.DetachBranch(row.ID, draft, b.deps.Now().UnixMilli()); err != nil {
		slog.Warn("ade: reconcile detach row", "scope", "ade", "branch", row.ID, "err", err)
		return ""
	}
	op := b.startAgentOp(ctx, opAgentReconcile, row.TaskID, "removed "+row.Name)
	op.Finish(oplog.StatusOK, "")
	b.notifyBoard()
	return fmt.Sprintf("the task row of %s left the task: its worktree and branch are gone", row.Name)
}

func hasOtherRow(tc *taskCtx, row model.AdeTaskBranch) bool {
	for _, br := range tc.branches {
		if br.CodeRepoID == row.CodeRepoID && br.ID != row.ID {
			return true
		}
	}
	return false
}

// adoptWorktree turns the worktree `git worktree add` made into the task's row: the repo's draft row
// takes the branch name, a row of that branch without a folder takes the folder, else a row is added.
func (b *TaskBoard) adoptWorktree(ctx context.Context, rec model.CodeRepo, h *gitHint, entry *gitsession.RepoEntry, inv []porcelain.InventoryRef) []string {
	path := h.cmd.Path
	if !filepath.IsAbs(path) {
		path = filepath.Join(h.dir, path)
	}
	path = filepath.Clean(path)
	seg, name := filepath.Base(path), h.cmd.Branch
	// A stopped git may be killed before it registers the worktree: adopt only what git holds.
	if headIn(inv, path) != name && headIn(inv, evalDir(path)) != name {
		return nil
	}
	mu := b.taskMu(h.taskID)
	mu.Lock()
	base := b.startBase(ctx, entry, inv, h.cmd.From, name)
	sb, fresh, err := b.adoptRow(rec, h, seg, name, base)
	mu.Unlock()
	if err != nil {
		slog.Warn("ade: adopt worktree", "scope", "ade", "task", h.taskID, "path", path, "err", err)
		return []string{"the worktree exists but Kira Space could not add it to the task: " + err.Error()}
	}
	if !fresh {
		return []string{fmt.Sprintf("worktree %s is the task's folder of %s", path, name)}
	}
	if err := b.startSetup(rec, sb, name, path, b.onSetupReady); err != nil {
		return []string{fmt.Sprintf("worktree %s is on the task; its setup could not start: %v", path, err)}
	}
	b.notifyBoard()
	if h.stopped {
		return []string{fmt.Sprintf("worktree %s is the task's folder of %s; its setup runs on (repos[].setup in state.yaml)", path, name)}
	}
	return []string{b.awaitRowSetup(ctx, sb, name, path)}
}

// adoptRow writes the row for a new worktree folder. fresh is false when the row already had its setup.
func (b *TaskBoard) adoptRow(rec model.CodeRepo, h *gitHint, seg, name, base string) (sb model.AdeTaskBranch, fresh bool, err error) {
	tc, err := b.loadTaskCtx(h.taskID)
	if err != nil {
		return sb, false, err
	}
	var draft, named *model.AdeTaskBranch
	for i, br := range tc.branches {
		switch {
		case br.CodeRepoID != rec.ID:
		case br.Name == name:
			named = &tc.branches[i]
		case br.Name == "":
			draft = &tc.branches[i]
		}
	}
	switch {
	case named != nil:
		if own := b.ownWorktreePath(rec.Name, *named); own != "" {
			if _, serr := fileservice.Host().Lstat(own); serr == nil {
				return *named, false, nil
			}
		}
		if named.WorktreeDir == "" {
			_, err = b.deps.Tasks.ReserveWorktreeDir(named.ID, seg)
		} else {
			err = b.deps.Tasks.ReplaceWorktreeDir(named.ID, named.WorktreeDir, seg)
		}
		named.WorktreeDir = seg
		return *named, err == nil, err
	case draft != nil:
		if err := b.deps.Tasks.SetBranchName(draft.ID, name); err != nil {
			return sb, false, err
		}
		if err := b.deps.Tasks.SetBranchOrigin(draft.ID, model.AdeBranchOriginAgent); err != nil {
			return sb, false, err
		}
		if _, err := b.deps.Tasks.ReserveWorktreeDir(draft.ID, seg); err != nil {
			return sb, false, err
		}
		if draft.Base == "" && base != "" {
			parent := baseRowID(tc, rec.ID, base, name)
			if err := b.deps.Tasks.SetBranchBase(draft.ID, base, parent, ""); err != nil {
				return sb, false, err
			}
			draft.Base, draft.BaseBranchID = base, parent
		}
		sb = *draft
		sb.Name, sb.Origin, sb.WorktreeDir = name, model.AdeBranchOriginAgent, seg
		return sb, true, nil
	}
	kind := model.AdeBranchKindMine
	if tc.task.Kind == model.AdeTaskKindParked {
		kind = model.AdeBranchKindParked
	}
	row := model.AdeTaskBranch{
		ID: ids.NewID(), TaskID: h.taskID, CodeRepoID: rec.ID, Kind: kind, Name: name,
		AddedAt: b.deps.Now().UnixMilli(), Origin: model.AdeBranchOriginAgent, WorktreeDir: seg,
	}
	row.Base, row.BaseBranchID = base, baseRowID(tc, rec.ID, base, name)
	sb, err = b.deps.Tasks.AddBranch(row)
	return sb, err == nil, err
}

// awaitRowSetup waits for the new worktree's prepare script, up to the call wait, and says how it ended.
func (b *TaskBoard) awaitRowSetup(ctx context.Context, sb model.AdeTaskBranch, name, path string) string {
	deadline := time.Now().Add(b.callWait())
	for time.Now().Before(deadline) {
		done := b.setupDone(sb.ID)
		row, err := b.deps.Tasks.GetSetup(sb.ID)
		if err != nil || row == nil || row.State != model.AdeSetupRunning {
			break
		}
		select {
		case <-ctx.Done():
			return fmt.Sprintf("worktree %s is the task's folder of %s", path, name)
		case <-done:
		case <-time.After(min(5*time.Second, time.Until(deadline))):
		}
	}
	row, err := b.deps.Tasks.GetSetup(sb.ID)
	switch {
	case err == nil && row != nil && row.State == model.AdeSetupRunning:
		return fmt.Sprintf("worktree %s is the task's folder of %s; its setup is still running (repos[].setup in state.yaml). Edit there when it shows done", path, name)
	case err == nil && row != nil && row.State == model.AdeSetupFailed:
		return fmt.Sprintf("worktree %s is the task's folder of %s; its setup failed: %s. Tell the user; do not edit until it is fixed", path, name, row.Note)
	}
	return fmt.Sprintf("worktree %s is ready: the task's folder of %s", path, name)
}

// startBase is the base a new worktree's row gets from git's start point: another row's branch stacks on
// it, a remote or local branch other than main names itself, anything else (main, a commit) is the default.
func (b *TaskBoard) startBase(ctx context.Context, entry *gitsession.RepoEntry, inv []porcelain.InventoryRef, from, name string) string {
	if from == "" {
		return ""
	}
	short := strings.TrimPrefix(from, "origin/")
	if short == name || short == "HEAD" {
		return ""
	}
	if mainRef, _, ok, err := entry.MainRef(ctx); err == nil && ok {
		if mainName, _ := mainDisplay(mainRef); mainName == short {
			return ""
		}
	}
	if branchExists(inv, short) || branchExists(inv, from) {
		return short
	}
	return ""
}

// baseRowID is the ID of the task row whose branch is the base, "" when the base is no row of this task.
func baseRowID(tc *taskCtx, codeRepoID, base, name string) string {
	if base == "" || base == name {
		return ""
	}
	for _, br := range tc.branches {
		if br.CodeRepoID == codeRepoID && br.Name == base {
			return br.ID
		}
	}
	return ""
}
