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

	"golang.org/x/sync/errgroup"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Archiving a task stops its work, removes its worktrees and moves it to history; ArchiveTask
// discards uncommitted changes only as its tokens confirm.

const archiveSnapshotTimeout = 5 * time.Second

type linkedBranch struct {
	sb    model.AdeTaskBranch
	path  string
	entry *gitsession.RepoEntry
}

func (b *TaskBoard) linkedBranches(ctx context.Context, tc *taskCtx) ([]linkedBranch, error) {
	var out []linkedBranch
	cache := b.newAttachCache()
	for _, sb := range tc.branches {
		lb, ok, err := b.linkedBranchIn(ctx, cache, sb)
		if err != nil {
			return nil, err
		}
		if ok {
			out = append(out, lb)
		}
	}
	return out, nil
}

// linkedBranchOf reports the branch's linked worktree; false when not created or at the repo root.
func (b *TaskBoard) linkedBranchOf(ctx context.Context, sb model.AdeTaskBranch) (linkedBranch, bool, error) {
	return b.linkedBranchIn(ctx, b.newAttachCache(), sb)
}

func (b *TaskBoard) linkedBranchIn(ctx context.Context, cache *attachCache, sb model.AdeTaskBranch) (linkedBranch, bool, error) {
	if sb.Name == "" {
		return linkedBranch{}, false, nil
	}
	at, err := cache.worktree(ctx, sb)
	if err != nil {
		return linkedBranch{}, false, err
	}
	path := at.attached
	if at.detached {
		path = at.own
	}
	if path == "" {
		return linkedBranch{}, false, nil
	}
	entry, err := b.openRepo(ctx, sb.CodeRepoID)
	if err != nil {
		return linkedBranch{}, false, err
	}
	if filepath.Clean(path) == filepath.Clean(entry.Summary.Root) {
		return linkedBranch{}, false, nil
	}
	return linkedBranch{sb: sb, path: path, entry: entry}, true, nil
}

func (b *TaskBoard) ArchiveRisk(ctx context.Context, taskID string) (adewire.ArchiveRisk, error) {
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return adewire.ArchiveRisk{}, err
	}
	linked, err := b.linkedBranches(ctx, tc)
	if err != nil {
		return adewire.ArchiveRisk{}, err
	}
	risks := make([]adewire.BranchRisk, len(linked))
	at := linkedIndex(linked)
	err = eachLinked(ctx, linked, func(ctx context.Context, lb linkedBranch) (err error) {
		risks[at[lb.sb.ID]], err = b.branchRisk(ctx, lb)
		return err
	})
	if err != nil {
		return adewire.ArchiveRisk{}, err
	}
	return adewire.ArchiveRisk{TaskID: taskID, Branches: risks}, nil
}

// linkedIndex maps each linked row to its slot, for a callback that fills a result slice.
func linkedIndex(linked []linkedBranch) map[string]int {
	at := make(map[string]int, len(linked))
	for i, lb := range linked {
		at[lb.sb.ID] = i
	}
	return at
}

// eachLinked runs fn over the linked worktrees concurrently, bounded; the first error cancels the
// rest, as a read should.
func eachLinked(ctx context.Context, linked []linkedBranch, fn func(context.Context, linkedBranch) error) error {
	g, gctx := errgroup.WithContext(ctx)
	g.SetLimit(boardFanOut)
	for _, lb := range linked {
		g.Go(func() error { return fn(gctx, lb) })
	}
	return g.Wait()
}

func (b *TaskBoard) branchRisk(ctx context.Context, lb linkedBranch) (adewire.BranchRisk, error) {
	status, err := lb.entry.WorktreeStatus(ctx, lb.path)
	if err != nil {
		return adewire.BranchRisk{}, err
	}
	dirty := toDirtyEntries(status)
	tip, mainTip, hasMain, err := b.archiveTips(ctx, lb)
	if err != nil {
		return adewire.BranchRisk{}, err
	}
	// A merge record holds only at its tip: a stale one must not hide unmerged work.
	merged := lb.sb.MergedAt != nil && tip != "" && lb.sb.MergedTip == tip
	unmerged := 0
	if !merged && hasMain && tip != "" {
		if unmerged, _, err = lb.entry.AheadBehind(ctx, tip, mainTip); err != nil {
			return adewire.BranchRisk{}, err
		}
	}
	res := atRisk(atRiskInput{
		Kind: lb.sb.Kind, Merged: merged, HasLinkedWorktree: true,
		DirtyCount: len(dirty), UnmergedAheadOfMain: unmerged,
	})
	pf, err := lb.entry.WorktreeRemovePreflight(ctx, lb.path)
	if err != nil {
		return adewire.BranchRisk{}, err
	}
	risk := adewire.BranchRisk{
		BranchID: lb.sb.ID, Worktree: lb.path, Dirty: []adewire.DirtyEntry{}, Unmerged: res.Unmerged,
		DirtyToken: pf.ConfirmToken,
	}
	for _, d := range dirty {
		risk.Dirty = append(risk.Dirty, adewire.DirtyEntry{Code: d.Code, Path: d.Path})
	}
	if pf.Verdict == "blocked" && len(pf.Blockers) > 0 {
		risk.Blocked = pf.Blockers[0].Kind
	}
	return risk, nil
}

// archiveTips resolves the branch's tip and the repo's main tip; tip is "" when the branch does not
// resolve.
func (b *TaskBoard) archiveTips(ctx context.Context, lb linkedBranch) (tip, mainTip string, hasMain bool, err error) {
	_, mainTip, hasMain, err = lb.entry.MainRef(ctx)
	if err != nil {
		return "", "", false, err
	}
	inv, err := lb.entry.BranchInventory(ctx)
	if err != nil {
		return "", "", false, err
	}
	remote, _ := lb.entry.DefaultRemote(ctx)
	if row, ok := resolveQueuedRef(inv, lb.sb.Name, remote); ok {
		tip = row.Tip
	}
	return tip, mainTip, hasMain, nil
}

func (b *TaskBoard) ArchiveTask(ctx context.Context, taskID string, discardTokens map[string]string) (retErr error) {
	// Block new launches first, then wait out launches already past their check: one lock/unlock
	// drains them.
	defer b.beginArchive(taskID)()
	barrier := b.taskMu(taskID)
	barrier.Lock()
	barrier.Unlock() //nolint:staticcheck // empty critical section drains in-flight launches
	b.awaitProvisions(taskID)
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return err
	}
	linked, err := b.linkedBranches(ctx, tc)
	if err != nil {
		return err
	}
	blockedKind := make([]string, len(linked))
	at := linkedIndex(linked)
	err = eachLinked(ctx, linked, func(ctx context.Context, lb linkedBranch) error {
		pf, err := lb.entry.WorktreeRemovePreflight(ctx, lb.path)
		if err == nil && pf.Verdict == "blocked" && len(pf.Blockers) > 0 {
			blockedKind[at[lb.sb.ID]] = pf.Blockers[0].Kind
		}
		return err
	})
	if err != nil {
		return err
	}
	var blocked []string
	for i, lb := range linked {
		if blockedKind[i] != "" {
			blocked = append(blocked, fmt.Sprintf("%s (%s)", lb.sb.Name, blockedKind[i]))
		}
	}
	if len(blocked) > 0 {
		return invalid("cannot archive: worktree of %s cannot be removed", strings.Join(blocked, ", "))
	}
	b.abandonTaskRequests(taskID)
	if err := b.stopTaskWork(tc); err != nil {
		return err
	}

	mu := b.taskMu(taskID)
	mu.Lock()
	defer func() {
		mu.Unlock()
		if retErr == nil {
			b.releaseTask(taskID)
		}
	}()
	if err := b.closeTaskTerminals(taskID); err != nil {
		return err
	}
	// Work is stopped, so dirty sets no longer move: compare every token once before any removal,
	// so a refusal never leaves worktrees gone.
	if err := eachLinked(ctx, linked, func(ctx context.Context, lb linkedBranch) error {
		return b.checkDiscard(ctx, lb, discardTokens[lb.sb.ID])
	}); err != nil {
		return err
	}
	if err := b.removeLinked(ctx, linked, discardTokens); err != nil {
		return err
	}
	b.closeTaskWindows(tc)
	b.snapshotChangeRequests(ctx, taskID, tc.branches)
	err = b.deps.Tasks.ArchiveTask(taskID, b.deps.Now().UnixMilli())
	if err == nil {
		for _, br := range tc.branches {
			b.forgetRows(br.ID)
		}
		b.removeClones(taskID)
		b.writeArchivedState(taskID)
	}
	b.touchHistory()
	if err != nil {
		return err
	}
	if err := b.deps.Sessions.ClearUnseenOfTask(taskID); err != nil {
		slog.Warn("ade: archive: clear unseen", "scope", "ade", "task", taskID, "err", err)
	}
	b.removeTaskDir(taskID)
	b.removeTaskWorktreeRoot(taskID)
	if b.files != nil {
		b.files.forgetTask(taskID)
	}
	b.goTracked(b.dropArchivedFolders)
	b.sweepBlobs()
	b.snapshotReviewComments(ctx, tc.branches)
	b.notifyBoard()
	b.notifySessions()
	return nil
}

// removeLinked removes the worktrees, repos concurrently and one repo's rows in order. Every repo
// is tried; the failed rows come back joined, in branch order, and removed ones stay removed.
func (b *TaskBoard) removeLinked(ctx context.Context, linked []linkedBranch, discardTokens map[string]string) error {
	rows := make([]model.AdeTaskBranch, len(linked))
	byID := make(map[string]linkedBranch, len(linked))
	for i, lb := range linked {
		rows[i] = lb.sb
		byID[lb.sb.ID] = lb
	}
	errs := b.perRepo(rows, func(sb model.AdeTaskBranch) error {
		return b.removeWorktree(ctx, byID[sb.ID], discardTokens[sb.ID])
	})
	var out []error
	for _, lb := range linked {
		if err := errs[lb.sb.ID]; err != nil {
			out = append(out, err)
		}
	}
	return errors.Join(out...)
}

func (b *TaskBoard) checkDiscard(ctx context.Context, lb linkedBranch, token string) error {
	pf, err := lb.entry.WorktreeRemovePreflight(ctx, lb.path)
	if err != nil {
		return err
	}
	if pf.Verdict != "dirty" {
		return nil
	}
	status, err := lb.entry.WorktreeStatus(ctx, lb.path)
	if err != nil {
		return err
	}
	return b.refuseDiscard(lb.sb.Name, len(toDirtyEntries(status)), pf.ConfirmToken, token)
}

// snapshotChangeRequests stores each row's change request so the archived view survives an
// unreachable host; best effort, failures log.
func (b *TaskBoard) snapshotChangeRequests(ctx context.Context, taskID string, rows []model.AdeTaskBranch) {
	ctx, cancel := context.WithTimeout(ctx, archiveSnapshotTimeout)
	defer cancel()
	repoIDs, byRepo := branchesByRepo(rows)
	crs := map[string]model.AdeChangeRequest{}
	var crMu sync.Mutex
	var g errgroup.Group
	g.SetLimit(boardFanOut)
	for _, id := range repoIDs {
		g.Go(func() error {
			entry, err := b.openRepo(ctx, id)
			if err != nil {
				slog.Warn("ade: archive snapshot: open repo", "scope", "ade", "repo", id, "err", err)
				return nil
			}
			_, _, found, _ := resolveRepoHost(ctx, entry, byRepo[id])
			crMu.Lock()
			defer crMu.Unlock()
			for branchID, cr := range found {
				crs[branchID] = model.AdeChangeRequest{Number: cr.Number, Title: cr.Title, State: cr.State, URL: cr.URL}
			}
			return nil
		})
	}
	_ = g.Wait()
	ids := make([]string, 0, len(rows))
	for _, r := range rows {
		ids = append(ids, r.ID)
	}
	if err := b.deps.Tasks.SetBranchChangeRequests(ids, crs); err != nil {
		slog.Warn("ade: archive snapshot: store", "scope", "ade", "task", taskID, "err", err)
	}
}

func (b *TaskBoard) stopTaskWork(tc *taskCtx) error {
	var waits []<-chan struct{}
	for _, sb := range tc.branches {
		if done := b.cancelLive(b.setupLive, sb.ID, errArchived); done != nil {
			waits = append(waits, done)
		}
	}
	for _, done := range waits {
		if err := b.awaitEnd(done); err != nil {
			return err
		}
	}
	return nil
}

func (b *TaskBoard) closeTaskTerminals(taskID string) error {
	rows, err := b.deps.Sessions.ListRunningTUI()
	if err != nil {
		return err
	}
	for _, s := range rows {
		if s.TaskID != taskID || s.TerminalID == "" {
			continue
		}
		if b.deps.CloseTerminal == nil {
			continue
		}
		if err := b.deps.CloseTerminal(s.TerminalID); err != nil {
			slog.Warn("ade: close task terminal", "scope", "ade", "task", taskID, "terminal", s.TerminalID, "err", err)
		}
	}
	return nil
}

func (b *TaskBoard) removeWorktree(ctx context.Context, lb linkedBranch, discardToken string) error {
	b.taskFiles.Close(lb.sb.ID)
	mu := b.repoMutex(lb.sb.CodeRepoID)
	mu.Lock()
	defer mu.Unlock()
	return b.removeWorktreeLocked(ctx, lb, discardToken)
}

// removeWorktreeLocked is removeWorktree for a caller holding the repo lock; uncommitted changes go
// only with discardToken, rechecked by the op's preflight.
func (b *TaskBoard) removeWorktreeLocked(ctx context.Context, lb linkedBranch, discardToken string) (err error) {
	end := b.beginWorktreeOp(lb.sb.ID, wtRemoving)
	defer func() { end(err) }()
	req := gitsession.OpRequest{Kind: "worktreeRemove", Path: lb.path}
	if discardToken != "" {
		req.ConfirmToken = &discardToken
	}
	trash, err := b.trashPath()
	if err != nil {
		return err
	}
	req.MoveAsideTo = trash
	res, err := lb.entry.RunOp(ctx, b.conn.ID, boardConnLabel, req)
	if err != nil || !res.OK {
		b.trashLive.Delete(trash)
	}
	if err != nil {
		return err
	}
	if res.OK {
		// The folder left its place under the gate; the recursive delete runs off it. Nothing is
		// there when git could not move it and removed it in place.
		b.goTracked(func() { b.dropTrash(trash) })
	} else {
		if res.Error != nil && res.Error.Kind == "ConfirmationRequired" {
			return b.refuseDiscard(lb.sb.Name, 0, "", discardToken)
		}
		msg := "worktree remove failed"
		if res.Error != nil {
			msg = res.Error.Message
		}
		return invalid("worktree of %s: %s", lb.sb.Name, msg)
	}
	return nil
}
