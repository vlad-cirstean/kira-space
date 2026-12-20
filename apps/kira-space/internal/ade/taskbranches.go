package ade

import (
	"cmp"
	"context"
	"log/slog"
	"slices"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/ids"
)

// A task holds one row per repo; detaching removes the task link and worktree, never the git
// branch.

// editableRow loads the row's task and refuses a change while anything works on it. Caller holds
// the task mutex.
func (b *TaskBoard) editableRow(ctx context.Context, taskID, branchID string) (*taskCtx, model.AdeTaskBranch, error) {
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return nil, model.AdeTaskBranch{}, err
	}
	if err := b.checkNotArchiving(taskID); err != nil {
		return nil, model.AdeTaskBranch{}, err
	}
	row, ok := tc.branch(branchID)
	if !ok {
		return nil, model.AdeTaskBranch{}, repos.ErrBranchMissing
	}
	label := cmp.Or(row.Name, tc.nick[row.CodeRepoID])
	b.runMu.Lock()
	_, setting := b.setupLive[row.ID]
	b.runMu.Unlock()
	if setting {
		return nil, model.AdeTaskBranch{}, invalid("a prepare script is running on %s", label)
	}
	wt := b.worktreePath(ctx, row)
	open, err := b.runningTUI(func(s model.AdeSession) bool {
		return s.BranchID == row.ID || (wt != "" && s.Cwd == wt)
	})
	if err != nil {
		return nil, model.AdeTaskBranch{}, err
	}
	if open != nil {
		return nil, model.AdeTaskBranch{}, invalid("a session is open on %s: close it first", label)
	}
	if tr := b.deps.Tracker; tr != nil && tr.hasPending(func(p pendingIntent) bool { return p.BranchID == row.ID }) {
		return nil, model.AdeTaskBranch{}, invalid("a session is starting on %s", label)
	}
	if err := b.checkNoClaim(row); err != nil {
		return nil, model.AdeTaskBranch{}, err
	}
	return tc, row, nil
}

// foreignRow refuses a row edit that renames, replaces or rebases someone else's branch.
func foreignRow(row model.AdeTaskBranch) error {
	if row.Kind == model.AdeBranchKindReview {
		return invalid("%s is someone else's branch; Kira never renames or rebases it", cmp.Or(row.Name, "the branch"))
	}
	return nil
}

// ownKind is the kind a row keeps when replaced by a branch this app creates: never review.
func ownKind(kind string) string {
	if kind == model.AdeBranchKindReview {
		return model.AdeBranchKindMine
	}
	return kind
}

func (b *TaskBoard) detachRow(ctx context.Context, old model.AdeTaskBranch, replacement *model.AdeTaskBranch, discardToken string) (worktreeErr, err error) {
	lb, linked, err := b.linkedBranchOf(ctx, old)
	if err != nil {
		return nil, err
	}
	if linked {
		worktreeErr, err = b.detachLinked(ctx, lb, old, replacement, discardToken)
	} else {
		err = b.deps.Tasks.DetachBranch(old.ID, replacement, b.deps.Now().UnixMilli())
	}
	if err != nil {
		return nil, err
	}
	b.afterDetach(ctx, old)
	return worktreeErr, nil
}

// afterDetach keeps what a detached named row shows after it left the task.
func (b *TaskBoard) afterDetach(ctx context.Context, old model.AdeTaskBranch) {
	if old.Name != "" {
		b.snapshotChangeRequests(ctx, old.TaskID, []model.AdeTaskBranch{old})
		b.snapshotReviewComments(ctx, []model.AdeTaskBranch{old})
	}
	b.forgetRows(old.ID)
}

// closeRowFilesWindow closes the row's Files window once the row has truly left the task; a
// replacement that may still fail keeps the window until it succeeds.
func (b *TaskBoard) closeRowFilesWindow(rowID string) {
	if key, ok := b.filesWin.keyOf(rowID); ok {
		if b.deps.CloseWindow != nil {
			b.deps.CloseWindow(key)
		}
		b.ForgetFilesWindow(key)
	}
}

// detachLinked checks, detaches the row and removes its worktree under the repo lock; row first, so
// a failed transaction leaves the worktree intact.
func (b *TaskBoard) detachLinked(ctx context.Context, lb linkedBranch, old model.AdeTaskBranch, replacement *model.AdeTaskBranch, discardToken string) (worktreeErr, err error) {
	mu := b.repoMutex(lb.sb.CodeRepoID)
	mu.Lock()
	defer mu.Unlock()
	risk, err := b.branchRisk(ctx, lb)
	if err != nil {
		return nil, err
	}
	if risk.Blocked != "" {
		text, err := b.blockedText(ctx, lb)
		if err != nil {
			return nil, err
		}
		return nil, invalid("the worktree of %s cannot be removed: %s", old.Name, text)
	}
	if len(risk.Dirty) > 0 {
		if err := b.refuseDiscard(old.Name, len(risk.Dirty), risk.DirtyToken, discardToken); err != nil {
			return nil, err
		}
	}
	b.taskFiles.Close(lb.sb.ID)
	if err := b.deps.Tasks.DetachBranch(old.ID, replacement, b.deps.Now().UnixMilli()); err != nil {
		return nil, err
	}
	if err := b.removeWorktreeLocked(ctx, lb, discardToken); err != nil {
		slog.Warn("ade: remove detached worktree", "scope", "ade", "branch", old.ID, "path", lb.path, "err", err)
		return err, nil
	}
	return nil, nil
}

// discardRefusal is nil when token confirms the worktree's uncommitted changes (current is their
// fingerprint); nothing is deleted either way.
func discardRefusal(name string, count int, current, token string) error {
	switch {
	case token == "" && count == 0:
		return invalid("the worktree of %s has uncommitted changes: commit them, or use Discard changes and remove", name)
	case token == "":
		return invalid("the worktree of %s has %d uncommitted changes: commit them, or use Discard changes and remove", name, count)
	case token != current:
		return invalid("the uncommitted changes of %s changed since you reviewed them: review them again before discarding", name)
	}
	return nil
}

// refuseDiscard is discardRefusal that also pushes the board on a stale token, so the client
// reloads.
func (b *TaskBoard) refuseDiscard(name string, count int, current, token string) error {
	err := discardRefusal(name, count, current, token)
	if err != nil && token != "" {
		b.notifyBoard()
	}
	return err
}

func (b *TaskBoard) blockedText(ctx context.Context, lb linkedBranch) (string, error) {
	pf, err := lb.entry.WorktreeRemovePreflight(ctx, lb.path)
	if err != nil {
		return "", err
	}
	return gitsession.WorktreeRemoveBlockedMessage(pf), nil
}

// removeRowBranch takes a created row's branch off the task and removes its worktree; the Remove
// branch menu uses it.
func (b *TaskBoard) removeRowBranch(ctx context.Context, tc *taskCtx, old model.AdeTaskBranch, discardToken string) (worktreeErr, err error) {
	worktreeErr, err = b.detachRow(ctx, old, b.replacementDraft(tc, old), discardToken)
	if err == nil {
		b.closeRowFilesWindow(old.ID)
	}
	return worktreeErr, err
}

// replacementDraft is the draft row that keeps the repo on the task when old is its last row; nil
// when another row holds the repo.
func (b *TaskBoard) replacementDraft(tc *taskCtx, old model.AdeTaskBranch) *model.AdeTaskBranch {
	if slices.ContainsFunc(tc.branches, func(br model.AdeTaskBranch) bool { return br.CodeRepoID == old.CodeRepoID && br.ID != old.ID }) {
		return nil
	}
	return &model.AdeTaskBranch{
		ID: ids.NewID(), TaskID: old.TaskID, CodeRepoID: old.CodeRepoID, Kind: ownKind(old.Kind), AddedAt: b.deps.Now().UnixMilli(),
		Base: old.Base, BaseBranchID: old.BaseBranchID, BaseInferred: old.BaseInferred, QueuedAfter: old.QueuedAfter,
	}
}

func (b *TaskBoard) checkFreshName(ctx context.Context, repoID, name string) error {
	rec, err := b.deps.CodeRepos.Get(repoID)
	if err != nil {
		return err
	}
	if rec == nil {
		return invalid("code repo %s not found", repoID)
	}
	msg, err := b.checkNewBranchName(ctx, *rec, name)
	if err != nil {
		return err
	}
	if msg != "" {
		return invalid("%s", msg)
	}
	mu := b.repoMutex(repoID)
	mu.Lock()
	defer mu.Unlock()
	entry, err := b.openRepo(ctx, repoID)
	if err != nil {
		return err
	}
	inv, err := entry.BranchInventory(ctx)
	if err != nil {
		return err
	}
	if branchExists(inv, name) {
		return invalid("branch %s already exists", name)
	}
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return err
	}
	if slices.ContainsFunc(live, func(br model.AdeTaskBranch) bool { return br.CodeRepoID == repoID && br.Name == name }) {
		return invalid("branch %s is already on a task", name)
	}
	return nil
}

// SetTaskBranch gives a row its branch: fills a branchless repo or replaces a created row's branch,
// existing or new.
func (b *TaskBoard) SetTaskBranch(ctx context.Context, args adewire.SetTaskBranchArgs) (adewire.Branch, error) {
	return joinOp(ctx, b, opKey("setBranch", args), func(ctx context.Context) (adewire.Branch, error) { return b.setTaskBranch(ctx, args) })
}

func (b *TaskBoard) setTaskBranch(ctx context.Context, args adewire.SetTaskBranchArgs) (adewire.Branch, error) {
	cur, err := b.deps.Tasks.GetBranch(args.BranchID)
	if err != nil {
		return adewire.Branch{}, err
	}
	mu := b.taskMu(cur.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, old, err := b.editableRow(ctx, cur.TaskID, args.BranchID)
	if err != nil {
		return adewire.Branch{}, err
	}
	if err := foreignRow(old); err != nil {
		return adewire.Branch{}, err
	}
	rec, err := b.deps.CodeRepos.Get(old.CodeRepoID)
	if err != nil {
		return adewire.Branch{}, err
	}
	if rec == nil {
		return adewire.Branch{}, invalid("code repo %s not found", old.CodeRepoID)
	}
	next := model.AdeTaskBranch{ID: ids.NewID(), TaskID: old.TaskID, CodeRepoID: old.CodeRepoID, Kind: ownKind(old.Kind), AddedAt: b.deps.Now().UnixMilli(), BaseInferred: true}
	if args.Existing {
		rmu := b.repoMutex(old.CodeRepoID)
		rmu.Lock()
		target, err := b.resolveExisting(ctx, old.CodeRepoID, args.Name, tc.task.Kind, false)
		rmu.Unlock()
		if err != nil {
			return adewire.Branch{}, err
		}
		next.Name, next.Kind = args.Name, target.kind
	} else {
		if err := b.checkFreshName(ctx, old.CodeRepoID, args.Name); err != nil {
			return adewire.Branch{}, err
		}
		next.Base, next.BaseBranchID, next.QueuedAfter = old.Base, old.BaseBranchID, old.QueuedAfter
		// A missing start point must refuse now: after the detach the old branch is gone.
		if err := b.checkStartPoint(ctx, tc.task.ID, old.CodeRepoID, next); err != nil {
			return adewire.Branch{}, err
		}
	}
	if _, err := b.detachRow(ctx, old, &next, args.DiscardToken); err != nil {
		return adewire.Branch{}, err
	}
	b.notifyBoard()
	if args.Existing {
		if next.Kind != model.AdeBranchKindReview {
			b.prepareAttached(ctx, next)
		}
	} else if err := b.createNamed(ctx, tc, *rec, &next, args.Name); err != nil {
		b.undoDetach(ctx, *rec, old, next.ID)
		return adewire.Branch{}, err
	}
	b.closeRowFilesWindow(old.ID)
	return b.wireRow(ctx, next.ID)
}

// undoDetach puts the detached row and its worktree back after the new branch failed, so the task
// keeps its old branch; best effort, what cannot be restored is logged.
func (b *TaskBoard) undoDetach(ctx context.Context, rec model.CodeRepo, old model.AdeTaskBranch, replacementID string) {
	if err := b.deps.Tasks.UndoDetach(old, replacementID); err != nil {
		slog.Warn("ade: restore detached branch row", "scope", "ade", "branch", old.ID, "err", err)
		b.notifyBoard()
		return
	}
	if old.Name != "" {
		res, err := b.ensureWorktree(ctx, rec, old, newBranchName{})
		if err != nil {
			slog.Warn("ade: restore detached worktree", "scope", "ade", "branch", old.ID, "err", err)
		} else if res.Fresh {
			if err := b.startSetup(rec, old, res.Name, res.Path); err != nil {
				slog.Warn("ade: restart setup of restored branch", "scope", "ade", "branch", old.ID, "err", err)
			}
		}
	}
	b.notifyBoard()
}

func (b *TaskBoard) createNamed(ctx context.Context, tc *taskCtx, rec model.CodeRepo, row *model.AdeTaskBranch, name string) error {
	res, err := b.ensureWorktree(ctx, rec, *row, newBranchName{title: taskTitle(tc.task, tc.branches), wanted: name})
	if err != nil {
		b.notifyBoard()
		return err
	}
	row.Name = res.Name
	if res.Fresh {
		// The branch exists now: a setup that cannot start is no failed change.
		if err := b.startSetup(rec, *row, res.Name, res.Path); err != nil {
			slog.Warn("ade: start setup of new branch", "scope", "ade", "branch", row.ID, "err", err)
		}
	}
	b.notifyBoard()
	return nil
}

// checkStartPoint refuses a new branch whose start point does not resolve; host tasks seed
// their own.
func (b *TaskBoard) checkStartPoint(ctx context.Context, taskID, repoID string, sb model.AdeTaskBranch) error {
	if host, err := b.hostOfTask(taskID); err != nil || host != "" {
		return err
	}
	rmu := b.repoMutex(repoID)
	rmu.Lock()
	defer rmu.Unlock()
	entry, err := b.openRepo(ctx, repoID)
	if err != nil {
		return err
	}
	_, err = b.startPoint(ctx, entry, sb)
	return err
}

func (b *TaskBoard) wireRow(ctx context.Context, branchID string) (adewire.Branch, error) {
	sb, err := b.deps.Tasks.GetBranch(branchID)
	if err != nil {
		return adewire.Branch{}, err
	}
	facts := b.repoFacts(ctx, sb.CodeRepoID, []model.AdeTaskBranch{sb}, nil)
	b.applyChecks(sb.CodeRepoID, facts)
	return facts.branches[sb.ID], nil
}

func (b *TaskBoard) RemoveTaskBranch(ctx context.Context, args adewire.RemoveTaskRowArgs) error {
	branchID := args.BranchID
	cur, err := b.deps.Tasks.GetBranch(branchID)
	if err != nil {
		return err
	}
	mu := b.taskMu(cur.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, old, err := b.editableRow(ctx, cur.TaskID, branchID)
	if err != nil {
		return err
	}
	if old.Name == "" {
		return invalid("the repo has no branch to remove")
	}
	if _, err := b.removeRowBranch(ctx, tc, old, args.DiscardToken); err != nil {
		return err
	}
	b.notifyBoard()
	return nil
}

func (b *TaskBoard) RemoveTaskRepo(ctx context.Context, args adewire.RemoveTaskRowArgs) error {
	branchID := args.BranchID
	cur, err := b.deps.Tasks.GetBranch(branchID)
	if err != nil {
		return err
	}
	mu := b.taskMu(cur.TaskID)
	mu.Lock()
	defer mu.Unlock()
	_, old, err := b.editableRow(ctx, cur.TaskID, branchID)
	if err != nil {
		return err
	}
	if _, err := b.detachRow(ctx, old, nil, args.DiscardToken); err != nil {
		return err
	}
	b.closeRowFilesWindow(old.ID)
	b.notifyBoard()
	return nil
}

// UpdateTaskRepo swaps the repo of a row whose branch is not created; its base resets to the new
// repo's main.
func (b *TaskBoard) UpdateTaskRepo(ctx context.Context, args adewire.UpdateTaskRepoArgs) (adewire.Branch, error) {
	cur, err := b.deps.Tasks.GetBranch(args.BranchID)
	if err != nil {
		return adewire.Branch{}, err
	}
	mu := b.taskMu(cur.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, old, err := b.editableRow(ctx, cur.TaskID, args.BranchID)
	if err != nil {
		return adewire.Branch{}, err
	}
	if err := foreignRow(old); err != nil {
		return adewire.Branch{}, err
	}
	if old.Name != "" {
		return adewire.Branch{}, invalid("the branch exists: remove it before changing the repo")
	}
	if err := b.requireRepos([]string{args.CodeRepoID}); err != nil {
		return adewire.Branch{}, err
	}
	if slices.ContainsFunc(tc.branches, func(br model.AdeTaskBranch) bool {
		return br.CodeRepoID == args.CodeRepoID && br.Name == "" && br.ID != old.ID
	}) {
		return adewire.Branch{}, repos.ErrDraftInRepo
	}
	next := model.AdeTaskBranch{ID: ids.NewID(), TaskID: old.TaskID, CodeRepoID: args.CodeRepoID, Kind: old.Kind, AddedAt: b.deps.Now().UnixMilli(), BaseInferred: true}
	if _, err := b.detachRow(ctx, old, &next, ""); err != nil {
		return adewire.Branch{}, err
	}
	b.closeRowFilesWindow(old.ID)
	b.notifyBoard()
	return zeroBranch(next, b.mainShortName(ctx, next.CodeRepoID), nil), nil
}
