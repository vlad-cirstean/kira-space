package ade

import (
	"context"
	"log/slog"
	"slices"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/crsnap"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// repowake.go: Kira tells the agent of a row that its pull request or its base changed. The message
// only says to look: the details are in state.yaml, and text from the host is never in a prompt.

// wakeRequests are the request values of Kira's notices.
var wakeRequests = []string{adewire.RequestCIFailed, adewire.RequestChangesRequested, adewire.RequestApproved, adewire.RequestConflicts}

// wakeOfTransition maps a change request transition to the request it wakes with.
var wakeOfTransition = map[string]string{
	"checksFailed": adewire.RequestCIFailed, "changesRequested": adewire.RequestChangesRequested,
	"approved": adewire.RequestApproved,
}

// repoWake messages the agent working in br: a running agent in its worktree, else the
// orchestrator, whose queue waits for its next launch. Kira starts no session.
func (b *TaskBoard) repoWake(br model.AdeTaskBranch, kind string) {
	if err := b.wakeAgent(br, kind); err != nil {
		slog.Warn("ade: repo notice", "scope", "ade", "task", br.TaskID, "branch", br.ID, "kind", kind, "err", err)
	}
}

func (b *TaskBoard) wakeAgent(br model.AdeTaskBranch, kind string) error {
	task, err := b.deps.Tasks.GetTask(br.TaskID)
	if err != nil {
		return err
	}
	if task.ArchivedAt != nil || task.DoneAt != nil || task.Kind != model.AdeTaskKindTask || br.Kind != model.AdeBranchKindMine {
		return nil
	}
	nicks, err := b.repoNicks()
	if err != nil {
		return err
	}
	// The file holds what the message points at, so it is written first.
	b.writeStateNow(br.TaskID, true)
	at, err := b.newAttachCache().worktree(b.ctx, br)
	if err != nil {
		slog.Debug("ade: repo notice worktree", "scope", "ade", "branch", br.ID, "err", err)
	}

	mu := b.taskMu(br.TaskID)
	mu.Lock()
	defer mu.Unlock()
	sessions, err := b.deps.Sessions.ListRunning(br.TaskID)
	if err != nil {
		return err
	}
	to := wakeRecipient(sessions, at)
	if open, err := b.openRequest(br.TaskID, to, br.ID, kind, true); err != nil || open {
		return err
	}
	text := llmprompts.AdeRepoChange.Text(b.prompts(), llmprompts.RepoChangeVars{Kind: kind, Repo: nicks[br.CodeRepoID], Branch: br.Name})
	d := eventData{Text: text, Request: kind, BranchID: br.ID, Branch: br.Name}
	_, err = b.postMessage(br.TaskID, kiraActor, to, d, mailTargets(sessions, to))
	return err
}

// wakeRecipient names the newest running TUI session in the row's worktree, else the orchestrator.
func wakeRecipient(sessions []model.AdeSession, at attachment) string {
	var dirs []string
	for _, p := range []string{at.attached, at.own} {
		if p != "" {
			dirs = append(dirs, evalDir(p))
		}
	}
	var newest *model.AdeSession
	for i, rec := range sessions {
		if rec.Mode != model.AdeSessionModeTUI || rec.Cwd == "" || !slices.Contains(dirs, evalDir(rec.Cwd)) {
			continue
		}
		if newest == nil || rec.StartedAt > newest.StartedAt {
			newest = &sessions[i]
		}
	}
	if newest == nil || orchestratorSession(*newest) {
		return mailOrchestrator
	}
	return sessionName(*newest)
}

// noticeHolds reports whether the fact behind an unsent notice still stands in the stored
// snapshots; an unreadable one keeps the notice.
func noticeHolds(kind, taskID, branchID string, snaps map[model.AdeTrackedKey]string) bool {
	var pr crsnap.CRSnap
	read := crsnap.DecodeCR(snaps[model.AdeTrackedKey{TaskID: taskID, ItemKey: "cr:" + branchID}], &pr)
	if read && pr.Present && !pr.Live() {
		return false
	}
	switch kind {
	case adewire.RequestCIFailed:
		return !read || pr.Present && pr.Failed()
	case adewire.RequestChangesRequested:
		return !read || pr.Present && pr.ReviewDecision == "CHANGES_REQUESTED"
	case adewire.RequestApproved:
		return !read || pr.Present && pr.ReviewDecision == "APPROVED"
	}
	var c crsnap.ConflictSnap
	return !crsnap.DecodeConflict(snaps[model.AdeTrackedKey{TaskID: taskID, ItemKey: "rebase:" + branchID}], &c) || c.Conflict
}

// conflictObservations reads each row's conflict state off the board. A check still running or
// failed, an updating repo and a missing branch say nothing, so the stored row stays.
func (b *TaskBoard) conflictObservations(ctx context.Context, created []model.AdeTaskBranch) []observation {
	if len(created) == 0 {
		return nil
	}
	rows, updating := b.stateBoardFacts(ctx, "", true)
	var out []observation
	for _, br := range created {
		wb, ok := rows[br.ID]
		if !ok || wb.Name != br.Name || wb.BranchMissing || wb.ConflictCheck != conflictDone || updating[br.CodeRepoID] {
			continue
		}
		snap := crsnap.ConflictSnap{Conflict: len(wb.ConflictsIfRebased) > 0}
		out = append(out, observation{taskID: br.TaskID, key: "rebase:" + br.ID, snap: snap.Encode()})
	}
	return out
}

// wakeConflicts wakes for each row that started to conflict with its base.
func (b *TaskBoard) wakeConflicts(created []model.AdeTaskBranch, transitions map[model.AdeTrackedKey]crTransition, snaps map[model.AdeTrackedKey]string) {
	for _, br := range created {
		tr, ok := transitions[model.AdeTrackedKey{TaskID: br.TaskID, ItemKey: "rebase:" + br.ID}]
		if ok && crsnap.ConflictStarted(tr.prev, tr.cur) && noticeHolds(adewire.RequestConflicts, br.TaskID, br.ID, snaps) {
			b.repoWake(br, adewire.RequestConflicts)
		}
	}
}

// dropEndedNotices takes away Kira's never sent notices whose fact ended. Every pass checks the
// stored snapshots, so a restart strands none.
func (b *TaskBoard) dropEndedNotices(snaps map[model.AdeTrackedKey]string) error {
	rows, err := b.deps.Tasks.UnsentNotices(wakeRequests)
	if err != nil {
		return err
	}
	ended := map[string][]string{}
	for _, r := range rows {
		if ev := decodeEvent(r); !noticeHolds(ev.Request, r.TaskID, ev.BranchID, snaps) {
			ended[r.TaskID] = append(ended[r.TaskID], r.ID)
		}
	}
	for taskID, ids := range ended {
		if err := b.dropUnsent(taskID, ids); err != nil {
			return err
		}
	}
	return nil
}

func (b *TaskBoard) dropUnsent(taskID string, ids []string) error {
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	if err := b.deps.Tasks.DropUnsent(ids); err != nil {
		return err
	}
	b.notifyBoardWith(taskChanged(taskID))
	return nil
}
