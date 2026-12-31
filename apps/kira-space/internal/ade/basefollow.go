package ade

import (
	"context"
	"crypto/sha256"
	"encoding/hex"
	"fmt"
	"log/slog"
	"slices"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// followBases keeps the base of each row Kira follows (base_inferred) right from git: an open
// change request's base ref, else the closest candidate once the row's tip or base moved. A
// source that cannot decide keeps the base. Runs inside a reconcile pass, on its snapshot.
func (b *TaskBoard) followBases(ctx context.Context, rec model.CodeRepo, entry *gitsession.RepoEntry, snap *reconSnap) {
	inv, err := snap.inventory(ctx)
	if err != nil {
		return
	}
	live, err := snap.liveRows()
	if err != nil {
		return
	}
	remote, _ := entry.DefaultRemote(ctx)
	var followed []string
	changed := false
	for _, row := range live {
		if row.CodeRepoID != rec.ID || row.Kind != model.AdeBranchKindMine || row.Name == "" || !row.BaseInferred || row.BasePendingFrom != "" || b.reconcileBusy(row) {
			continue
		}
		followed = append(followed, row.ID)
		want, ok := b.wantedBase(ctx, rec, entry, inv, remote, live, row)
		if ok && want != row.Base && b.writeFollowedBase(ctx, row, want) {
			changed = true
		}
	}
	var keep []string
	for _, row := range live {
		if row.CodeRepoID != rec.ID || slices.Contains(followed, row.ID) {
			keep = append(keep, row.ID)
		}
	}
	b.pruneSeen(seenBase, keep)
	if changed {
		snap.live = nil
		b.repoMoved(rec.ID)
		b.notifyBoard()
	}
}

// wantedBase is the base git shows for row; ok is false when nothing is to decide this pass.
func (b *TaskBoard) wantedBase(ctx context.Context, rec model.CodeRepo, entry *gitsession.RepoEntry, inv []porcelain.InventoryRef, remote string, live []model.AdeTaskBranch, row model.AdeTaskBranch) (string, bool) {
	if base, ok := changeRequestBase(ctx, entry, inv, remote, row); ok {
		return base, true
	}
	me, ok := localBranch(inv, row.Name)
	if !ok {
		return "", false
	}
	// The key holds only what baseCands reads: the row's tip and base, main, the current base and
	// the task's other rows with their tips, base links (a row stacked on this one is no candidate)
	// and archived flag. An unrelated ref moving leaves it, and the pass, alone.
	h := sha256.New()
	h.Write([]byte(me.Tip + "\x00" + row.Base))
	if _, mainTip, ok, err := entry.MainRefIn(ctx, inv); err == nil && ok {
		h.Write([]byte("\x00main=" + mainTip))
	}
	if row.Base != "" {
		if r, ok := resolveBaseRow(inv, row.Base, remote); ok {
			h.Write([]byte("\x00base=" + r.Tip))
		}
	}
	for _, o := range live {
		if o.TaskID != row.TaskID || o.CodeRepoID != rec.ID || o.Name == "" || o.Name == row.Name {
			continue
		}
		h.Write([]byte("\x00" + o.ID + "<" + o.BaseBranchID))
		if o.ArchivedAt != nil {
			h.Write([]byte(",archived"))
		}
		if r, ok := localBranch(inv, o.Name); ok {
			h.Write([]byte("\x00" + o.Name + "=" + r.Tip))
		}
	}
	key := hex.EncodeToString(h.Sum(nil))
	if b.seenIs(seenBase, row.ID, key) {
		return "", false
	}
	tc, err := b.loadTaskCtx(row.TaskID)
	if err != nil {
		return "", false
	}
	want := pickBase(row.Base, b.baseCands(ctx, entry, rec, tc, inv, me, row.Name, row.Base))
	b.setSeen(seenBase, row.ID, key)
	return want, true
}

// changeRequestBase is the base ref of the row's open change request, from the cache only, when it
// names main or a branch the repo holds.
func changeRequestBase(ctx context.Context, entry *gitsession.RepoEntry, inv []porcelain.InventoryRef, remote string, row model.AdeTaskBranch) (string, bool) {
	cr, _, ok := entry.CachedBranchChangeRequest(ctx, row.Name)
	if !ok || (cr.State != "open" && cr.State != "draft") || cr.BaseRef == "" || cr.BaseRef == row.Name {
		return "", false
	}
	if mainRef, _, ok, err := entry.MainRefIn(ctx, inv); err == nil && ok {
		if name, _ := mainDisplay(mainRef); name == cr.BaseRef {
			return "", true
		}
	}
	if _, ok := resolveBaseRow(inv, cr.BaseRef, remote); ok {
		return cr.BaseRef, true
	}
	return "", false
}

// writeFollowedBase stores want unless an owner or agent set the base since row was read.
func (b *TaskBoard) writeFollowedBase(ctx context.Context, row model.AdeTaskBranch, want string) bool {
	mu := b.taskMu(row.TaskID)
	mu.Lock()
	defer mu.Unlock()
	fresh, err := b.deps.Tasks.GetBranch(row.ID)
	if err != nil || fresh.ArchivedAt != nil || !fresh.BaseInferred || fresh.Base != row.Base || fresh.BasePendingFrom != "" {
		return false
	}
	var op *oplog.Op
	err = b.setFollowedBase(row, want, func() {
		op = b.startAgentOp(ctx, opAgentReconcile, row.TaskID, fmt.Sprintf("base of %s: %s to %s", row.Name, cmpNonEmpty(row.Base, "main"), cmpNonEmpty(want, "main")))
	})
	if err != nil {
		// A cycle keeps the old base; the next pass asks again.
		slog.Debug("ade: follow base", "scope", "ade", "branch", row.ID, "err", err)
		if op != nil {
			op.Finish(oplog.StatusError, err.Error())
		}
		return false
	}
	op.Finish(oplog.StatusOK, "")
	b.markStateDirty(row.TaskID, false)
	return true
}

// setFollowedBase stores a followed base with the cycle check; before runs once the check passed.
// The caller holds the task mutex.
func (b *TaskBoard) setFollowedBase(row model.AdeTaskBranch, want string, before func()) error {
	tc, err := b.loadTaskCtx(row.TaskID)
	if err != nil {
		return err
	}
	parent := baseRowID(tc, row.CodeRepoID, want, row.Name)
	var parents []parentRef
	if parent != "" {
		parents = []parentRef{{id: parent}}
	}
	return b.writeLinks(row.ID, parents, func() error {
		before()
		return b.deps.Tasks.SetBranchBaseInferred(row.ID, want, parent)
	})
}

// followSwitchBase re-reads the start point of the branch a followed row's worktree switched to.
// The caller holds the task mutex and runs inside the switch's op.
func (b *TaskBoard) followSwitchBase(ctx context.Context, entry *gitsession.RepoEntry, inv []porcelain.InventoryRef, row model.AdeTaskBranch, head string) {
	if !row.BaseInferred || row.BasePendingFrom != "" {
		return
	}
	from, ok := entry.BranchCreatedFrom(ctx, head)
	if !ok {
		return
	}
	want, known := b.startBase(ctx, entry, inv, from, head)
	if !known || want == row.Base {
		return
	}
	if err := b.setFollowedBase(row, want, func() {}); err != nil {
		slog.Debug("ade: follow switched base", "scope", "ade", "branch", row.ID, "err", err)
		return
	}
	b.markStateDirty(row.TaskID, false)
}

// seenKind names one per-row memo of the passive passes.
type seenKind int

const (
	seenBase seenKind = iota
	seenGone
)

func (b *TaskBoard) seenIs(kind seenKind, rowID, key string) bool {
	t := &b.passive
	t.mu.Lock()
	defer t.mu.Unlock()
	t.init()
	return t.seen[kind][rowID] == key
}

func (b *TaskBoard) setSeen(kind seenKind, rowID, key string) {
	t := &b.passive
	t.mu.Lock()
	defer t.mu.Unlock()
	t.init()
	t.seen[kind][rowID] = key
}

// pruneSeen forgets the rows of kind that are not in keep.
func (b *TaskBoard) pruneSeen(kind seenKind, keep []string) {
	t := &b.passive
	t.mu.Lock()
	defer t.mu.Unlock()
	t.init()
	for id := range t.seen[kind] {
		if !slices.Contains(keep, id) {
			delete(t.seen[kind], id)
		}
	}
}
