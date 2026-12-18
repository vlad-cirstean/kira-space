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

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/fswatch"
	"github.com/kirathecat/kira-studio/internal/ids"
)

const opAgentReconcile = "agentReconcile"

type gitHint struct {
	cmd     execcmd.GitCmd
	taskID  string
	dir     string
	nick    string
	stopped bool
	// merge marks a worktree add made under a merge grant: it is not a task branch.
	merge bool
}

// reconCause is why a reconcile pass runs: hint is the exec or state git command that made it,
// trigger is "exec", "watch", "tool" or "stop".
type reconCause struct {
	hint    *gitHint
	trigger string
}

// afterGit runs the reconcile pass for what a state call did.
func (b *TaskBoard) afterGit(ctx context.Context, p *gitPlanned, stopped bool) []string {
	h := &gitHint{cmd: p.cmd, taskID: p.tc.task.ID, dir: p.dir, nick: p.nick, stopped: stopped, merge: p.grant != nil}
	return b.reconcileRepo(ctx, p.rec, reconCause{hint: h, trigger: "exec"})
}

// reconcileRepo is the one path that moves task rows from git state, whatever ran git: exec,
// `state`, the agent's own shell or a person. Passes are serialised per repo. Notes are for an exec
// caller's result.
func (b *TaskBoard) reconcileRepo(ctx context.Context, rec model.CodeRepo, c reconCause) (notes []string) {
	mu := b.reconMus.get(rec.ID)
	mu.Lock()
	defer mu.Unlock()
	entry, err := b.openRepo(ctx, rec.ID)
	if err != nil {
		return nil
	}
	snap := &reconSnap{b: b, entry: entry, repoID: rec.ID}
	if h := c.hint; h != nil && h.cmd.Op == execcmd.GitWorktreeAdd && !h.merge {
		if inv, err := snap.inventory(ctx); err == nil {
			notes = b.adoptWorktree(ctx, rec, h, entry, inv)
			snap.moved()
		}
	}
	live, err := snap.liveRows()
	if err != nil {
		return notes
	}
	for _, row := range live {
		if row.CodeRepoID != rec.ID || row.Name == "" || row.Kind != model.AdeBranchKindMine || !ownsFolder(row) {
			continue
		}
		if note := b.followRow(ctx, rec, row, snap); note != "" {
			snap.moved()
			notes = append(notes, note)
		}
	}
	snap.moved()
	b.placeWorktrees(ctx, rec, entry, snap)
	b.recordPushes(ctx, rec, entry, snap, c.trigger)
	return notes
}

// pushBaseline holds every remote ref tip of a repo as of its previous pass. The first pass of a
// repo after start only seeds it, so a restart records no push.
type pushBaseline struct {
	tips      map[string]map[string]string // repo id, remote ref, tip
	seeded    map[string]bool
	refreshed map[string]time.Time // last PR refresh per repo
}

// refTips maps a remote ref to its tip.
type refTips map[string]string

func remoteTips(inv []porcelain.InventoryRef) refTips {
	now := refTips{}
	for _, r := range inv {
		if r.Remote != "" {
			now[r.Ref] = r.Tip
		}
	}
	return now
}

// swapPushTips stores the repo's remote tips and returns whether it had a previous pass, and the
// tips that pass saw.
func (b *TaskBoard) swapPushTips(repoID string, now refTips) (bool, refTips) {
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.pushes.tips == nil {
		b.pushes = pushBaseline{tips: map[string]map[string]string{}, seeded: map[string]bool{}}
	}
	seeded, before := b.pushes.seeded[repoID], b.pushes.tips[repoID]
	b.pushes.seeded[repoID] = true
	b.pushes.tips[repoID] = now
	return seeded, before
}

// recordPushes logs a push when a row's remote ref moved, since the repo's previous pass, to the
// row's own tip. A ref absent then counts as moved; a row adopted onto a branch already on the
// remote sees no move. A fetch moves the remote tip to commits the row lacks, so it never matches.
// Exec push and Bash push look the same here: the remote moved.
func (b *TaskBoard) recordPushes(ctx context.Context, rec model.CodeRepo, entry *gitsession.RepoEntry, snap *reconSnap, trigger string) {
	inv, err := snap.inventory(ctx)
	if err != nil {
		return
	}
	live, err := snap.liveRows()
	if err != nil {
		return
	}
	defaultRemote, _ := entry.DefaultRemote(ctx)
	seeded, before := b.swapPushTips(rec.ID, remoteTips(inv))
	pushed, hasPushed := false, false
	for _, row := range live {
		if row.CodeRepoID != rec.ID || row.Name == "" || row.Kind != model.AdeBranchKindMine {
			continue
		}
		local, ok := localBranch(inv, row.Name)
		if !ok {
			continue
		}
		remote, _ := remoteRefOf(inv, local, defaultRemote)
		hasPushed = hasPushed || remote.Tip != "" && remote.Tip == local.Tip
		if !seeded || remote.Tip == "" || remote.Tip == before[remote.Ref] || remote.Tip != local.Tip {
			continue
		}
		if b.recordPush(row, remote, local.Tip) {
			pushed = true
		}
	}
	// `gh pr create` moves no ref: a pushed row asks the host again at a tool end or stop, at most
	// once per prRefreshGap.
	if pushed || hasPushed && (trigger == "stop" || trigger == "tool") && b.prRefreshDue(rec.ID) {
		entry.RefreshChangeRequests()
	}
}

const prRefreshGap = 20 * time.Second

func (b *TaskBoard) prRefreshDue(codeRepoID string) bool {
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.pushes.refreshed == nil {
		b.pushes.refreshed = map[string]time.Time{}
	}
	if time.Since(b.pushes.refreshed[codeRepoID]) < prRefreshGap {
		return false
	}
	b.pushes.refreshed[codeRepoID] = time.Now()
	return true
}

func (b *TaskBoard) recordPush(row model.AdeTaskBranch, remote porcelain.InventoryRef, tip string) bool {
	mu := b.taskMu(row.TaskID)
	mu.Lock()
	defer mu.Unlock()
	target := remote.Remote + "/" + remote.Short
	err := b.appendEvent(row.TaskID, adewire.EventPush, kiraActor, eventData{BranchID: row.ID, Branch: row.Name, Target: target, To: tip[:min(12, len(tip))]})
	if err != nil {
		slog.Warn("ade: record push", "scope", "ade", "branch", row.ID, "err", err)
		return false
	}
	return true
}

// reconTimer debounces one repo's passes and remembers why they were asked.
type reconTimer struct {
	d        *fswatch.Debouncer
	mu       sync.Mutex
	triggers map[string]bool
}

// reconPriority orders triggers: the pass runs as the strongest one asked since the last pass.
var reconPriority = []string{"stop", "tool", "watch"}

func (t *reconTimer) take() string {
	t.mu.Lock()
	defer t.mu.Unlock()
	got := "watch"
	for _, name := range reconPriority {
		if t.triggers[name] {
			got = name
			break
		}
	}
	t.triggers = map[string]bool{}
	return got
}

func (b *TaskBoard) reconTimerFor(codeRepoID string) *reconTimer {
	b.mu.Lock()
	defer b.mu.Unlock()
	if b.recon == nil {
		b.recon = map[string]*reconTimer{}
	}
	t, ok := b.recon[codeRepoID]
	if !ok {
		t = &reconTimer{triggers: map[string]bool{}}
		t.d = fswatch.NewDebouncer(300*time.Millisecond, 2*time.Second, func() {
			b.runTracked(func() { b.reconcileScheduled(codeRepoID, t.take()) })
		})
		b.recon[codeRepoID] = t
	}
	return t
}

// scheduleReconcile arms the repo's debounced pass (quiet 300 ms, at most 2 s late).
func (b *TaskBoard) scheduleReconcile(codeRepoID, trigger string) {
	if b.ctx.Err() != nil {
		return
	}
	t := b.reconTimerFor(codeRepoID)
	t.mu.Lock()
	t.triggers[trigger] = true
	t.mu.Unlock()
	t.d.Schedule()
}

func (b *TaskBoard) reconcileScheduled(codeRepoID, trigger string) {
	rec, err := b.deps.CodeRepos.Get(codeRepoID)
	if err != nil || rec == nil {
		return
	}
	b.reconcileRepo(b.ctx, *rec, reconCause{trigger: trigger})
}

func (b *TaskBoard) stopReconcilers() {
	b.mu.Lock()
	timers := b.recon
	b.recon = nil
	b.mu.Unlock()
	for _, t := range timers {
		t.d.Stop()
	}
}

func (b *TaskBoard) setupRunning(rowID string) bool {
	b.runMu.Lock()
	defer b.runMu.Unlock()
	_, ok := b.setupLive[rowID]
	return ok
}

func (b *TaskBoard) reconcileBusy(row model.AdeTaskBranch) bool {
	return b.setupRunning(row.ID)
}

// reconSnap is the repo state one reconcile pass reads (the lean ref snapshot);
// a row that changed anything calls moved.
type reconSnap struct {
	b      *TaskBoard
	entry  *gitsession.RepoEntry
	repoID string
	live   []model.AdeTaskBranch
	inv    []porcelain.InventoryRef
	wts    []porcelain.WorktreeRecord
	hasInv bool
}

func (s *reconSnap) inventory(ctx context.Context) ([]porcelain.InventoryRef, error) {
	if !s.hasInv {
		mu := s.b.repoMutex(s.repoID)
		mu.Lock()
		inv, wts, err := s.entry.RefSnapshot(ctx)
		mu.Unlock()
		if err != nil {
			return nil, err
		}
		s.inv, s.wts, s.hasInv = inv, wts, true
	}
	return s.inv, nil
}

func (s *reconSnap) liveRows() ([]model.AdeTaskBranch, error) {
	if s.live == nil {
		live, err := s.b.deps.Tasks.BranchesLive()
		if err != nil {
			return nil, err
		}
		s.live = live
	}
	return s.live, nil
}

func (s *reconSnap) moved() { s.inv, s.wts, s.hasInv, s.live = nil, nil, false, nil }

func (b *TaskBoard) followRow(ctx context.Context, rec model.CodeRepo, row model.AdeTaskBranch, snap *reconSnap) string {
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
	inv, err := snap.inventory(ctx)
	if err != nil {
		return ""
	}
	own := b.ownWorktreePath(rec.Name, row)
	if _, statErr := fileservice.Host().Lstat(own); statErr != nil {
		return "" // a removed folder shows as branchMissing; the row stays until the user acts
	}
	head := headIn(inv, own)
	if head == "" || head == row.Name {
		return ""
	}
	live, err := snap.liveRows()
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

// adoptWorktree turns the worktree `git worktree add` made into the task's row: the draft row takes
// the branch name, else a row is added.
func (b *TaskBoard) adoptWorktree(ctx context.Context, rec model.CodeRepo, h *gitHint, entry *gitsession.RepoEntry, inv []porcelain.InventoryRef) []string {
	path := h.cmd.Path
	if !filepath.IsAbs(path) {
		path = filepath.Join(h.dir, path)
	}
	path = filepath.Clean(path)
	seg, name := b.worktreeDirOf(rec.Name, path), h.cmd.Branch
	// A stopped git may be killed before it registers the worktree: adopt only what git holds.
	if headIn(inv, path) != name && headIn(inv, evalDir(path)) != name {
		return nil
	}
	mu := b.taskMu(h.taskID)
	mu.Lock()
	base := b.startBase(ctx, entry, inv, h.cmd.From, name)
	sb, fresh, err := b.adoptRow(rec, h.taskID, seg, name, base, false)
	mu.Unlock()
	if err != nil {
		slog.Warn("ade: adopt worktree", "scope", "ade", "task", h.taskID, "path", path, "err", err)
		return []string{"the worktree exists but Kira Space could not add it to the task: " + err.Error()}
	}
	if !fresh {
		return []string{fmt.Sprintf("worktree %s is the task's folder of %s", path, name)}
	}
	if err := b.startSetup(rec, sb, name, path); err != nil {
		return []string{fmt.Sprintf("worktree %s is on the task; its setup could not start: %v", path, err)}
	}
	b.notifyBoard()
	if h.stopped {
		return []string{fmt.Sprintf("worktree %s is the task's folder of %s; its setup runs on (repos[].setup in state.yaml)", path, name)}
	}
	return []string{b.awaitRowSetup(ctx, sb, name, path)}
}

// adoptRow gives the task a row for the worktree at seg: a draft row takes the name, else a row is
// added. inferred marks a base Kira worked out from git rather than git's own start point.
func (b *TaskBoard) adoptRow(rec model.CodeRepo, taskID, seg, name, base string, inferred bool) (sb model.AdeTaskBranch, fresh bool, err error) {
	tc, err := b.loadTaskCtx(taskID)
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
		return b.adoptNamedRow(rec, named, seg)
	case draft != nil:
		return b.adoptDraftRow(tc, rec, draft, seg, name, base, inferred)
	}
	return b.addAdoptedRow(tc, rec, seg, name, base, inferred)
}

// adoptNamedRow points the task's row already named name at the worktree folder seg.
func (b *TaskBoard) adoptNamedRow(rec model.CodeRepo, named *model.AdeTaskBranch, seg string) (model.AdeTaskBranch, bool, error) {
	if own := b.ownWorktreePath(rec.Name, *named); own != "" {
		if _, serr := fileservice.Host().Lstat(own); serr == nil {
			return *named, false, nil
		}
	}
	var err error
	if named.WorktreeDir == "" {
		_, err = b.deps.Tasks.ReserveWorktreeDir(named.ID, seg)
	} else {
		err = b.deps.Tasks.ReplaceWorktreeDir(named.ID, named.WorktreeDir, seg)
	}
	named.WorktreeDir = seg
	return *named, err == nil, err
}

// adoptDraftRow names the task's draft row after the worktree at seg.
func (b *TaskBoard) adoptDraftRow(tc *taskCtx, rec model.CodeRepo, draft *model.AdeTaskBranch, seg, name, base string, inferred bool) (model.AdeTaskBranch, bool, error) {
	if err := b.deps.Tasks.SetBranchName(draft.ID, name); err != nil {
		return model.AdeTaskBranch{}, false, err
	}
	if err := b.deps.Tasks.SetBranchOrigin(draft.ID, model.AdeBranchOriginAgent); err != nil {
		return model.AdeTaskBranch{}, false, err
	}
	if _, err := b.deps.Tasks.ReserveWorktreeDir(draft.ID, seg); err != nil {
		return model.AdeTaskBranch{}, false, err
	}
	if draft.Base == "" && base != "" {
		parent := baseRowID(tc, rec.ID, base, name)
		if err := b.setAdoptedBase(draft.ID, base, parent, inferred); err != nil {
			return model.AdeTaskBranch{}, false, err
		}
		draft.Base, draft.BaseBranchID, draft.BaseInferred = base, parent, inferred
	}
	sb := *draft
	sb.Name, sb.Origin, sb.WorktreeDir = name, model.AdeBranchOriginAgent, seg
	return sb, true, nil
}

// addAdoptedRow adds a new row for the worktree at seg.
func (b *TaskBoard) addAdoptedRow(tc *taskCtx, rec model.CodeRepo, seg, name, base string, inferred bool) (sb model.AdeTaskBranch, fresh bool, err error) {
	kind := model.AdeBranchKindMine
	if tc.task.Kind == model.AdeTaskKindParked {
		kind = model.AdeBranchKindParked
	}
	row := model.AdeTaskBranch{
		ID: ids.NewID(), TaskID: tc.task.ID, CodeRepoID: rec.ID, Kind: kind, Name: name,
		AddedAt: b.deps.Now().UnixMilli(), Origin: model.AdeBranchOriginAgent, WorktreeDir: seg,
	}
	row.Base, row.BaseBranchID = base, baseRowID(tc, rec.ID, base, name)
	if sb, err = b.deps.Tasks.AddBranch(row); err != nil {
		return sb, false, err
	}
	if inferred && base != "" {
		if err = b.deps.Tasks.SetBranchBaseInferred(sb.ID, base, row.BaseBranchID); err != nil {
			return sb, false, err
		}
		sb.BaseInferred = true
	}
	// AddBranch does not store the folder.
	if _, err = b.deps.Tasks.ReserveWorktreeDir(sb.ID, seg); err != nil {
		return sb, false, err
	}
	sb.WorktreeDir = seg
	return sb, true, nil
}

func (b *TaskBoard) setAdoptedBase(id, base, parent string, inferred bool) error {
	if inferred {
		return b.deps.Tasks.SetBranchBaseInferred(id, base, parent)
	}
	return b.deps.Tasks.SetBranchBase(id, base, parent, "")
}

// inferBase picks the base of a row adopted without git's start point: the task's own row tip or
// the repo's main that is an ancestor of tip with the fewest commits since. "" means main by
// default, which carries no mark.
func (b *TaskBoard) inferBase(ctx context.Context, entry *gitsession.RepoEntry, rec model.CodeRepo, tc *taskCtx, inv []porcelain.InventoryRef, name string) string {
	me, ok := localBranch(inv, name)
	if !ok {
		return ""
	}
	caches, _ := b.cachesFor(rec.ID)
	best, bestN := "", -1
	if _, mainTip, ok, err := entry.MainRef(ctx); err == nil && ok {
		if ahead, behind, err := aheadBehind(ctx, entry, caches, mainTip, me.Tip); err == nil && ahead == 0 {
			bestN = behind
		}
	}
	for _, br := range tc.branches {
		if br.CodeRepoID != rec.ID || br.Name == "" || br.Name == name || br.ArchivedAt != nil {
			continue
		}
		row, ok := localBranch(inv, br.Name)
		if !ok {
			continue
		}
		ahead, behind, err := aheadBehind(ctx, entry, caches, row.Tip, me.Tip)
		if err != nil || ahead != 0 {
			continue
		}
		if bestN < 0 || behind < bestN {
			best, bestN = br.Name, behind
		}
	}
	return best
}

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

// startBase is the base a new worktree's row gets from git's start point: another row's branch,
// else a named branch, else the default.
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
