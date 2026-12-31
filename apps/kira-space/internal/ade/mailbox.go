package ade

import (
	"context"
	"fmt"
	"log/slog"
	"slices"
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// mailbox.go: messages between the orchestrator, step agents and the user. Every send is a timeline
// event; a message reaches an open session at its next turn end, or at once when the session idles.

// Recipients that are not agent names.
const (
	mailOrchestrator = "orchestrator"
	mailUser         = "user"
)

// sessionName is the name a session answers to: its given name, else its id.
func sessionName(rec model.AdeSession) string {
	return cmpNonEmpty(rec.Name, rec.ID)
}

// orchestratorSession reports a task TUI session with no name: the orchestrator.
func orchestratorSession(rec model.AdeSession) bool {
	return rec.Mode == model.AdeSessionModeTUI && rec.Name == ""
}

// actorOf names the writer of a state call.
func (b *TaskBoard) actorOf(call agentmcp.SpaceCall) eventActor {
	a := eventActor{role: model.AdeActorStep, session: call.SessionID, name: call.StepID}
	if call.Role == agentmcp.RoleOrchestrator {
		a.role = model.AdeActorOrchestrator
	}
	if call.SessionID != "" {
		if rec, err := b.deps.Sessions.Get(call.SessionID); err == nil && rec != nil {
			a.name = sessionName(*rec)
		}
	}
	return a
}

// mailTargets are the running sessions of the task that answer to `to`.
func mailTargets(sessions []model.AdeSession, to string) []model.AdeSession {
	var out []model.AdeSession
	for _, rec := range sessions {
		if (to == mailOrchestrator && orchestratorSession(rec)) || (to != mailOrchestrator && sessionName(rec) == to) {
			out = append(out, rec)
		}
	}
	return out
}

// SendMessage implements agentmcp.SpaceTools.
func (b *TaskBoard) SendMessage(ctx context.Context, call agentmcp.SpaceCall, to, text, branch string) (res agentmcp.MessageResult, err error) {
	err = b.reconcileOnMiss(ctx, call, missHint{}, func() error {
		var err error
		res, err = b.sendMessage(call, to, text, branch)
		return err
	})
	return res, err
}

func (b *TaskBoard) sendMessage(call agentmcp.SpaceCall, to, text, branch string) (agentmcp.MessageResult, error) {
	mu := b.taskMu(call.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.spaceCtx(call.TaskID)
	if err != nil {
		return agentmcp.MessageResult{}, err
	}
	d := eventData{Text: text}
	if branch != "" {
		if to != mailUser {
			return agentmcp.MessageResult{}, agentmcp.ToolError("branch goes with to: user, to ask them to review it.")
		}
		i := slices.IndexFunc(tc.branches, func(sb model.AdeTaskBranch) bool { return sb.Name == branch })
		if i < 0 {
			return agentmcp.MessageResult{}, rowMiss{fmt.Sprintf("no branch named %q on this task.", branch)}
		}
		d.BranchID, d.Branch = tc.branches[i].ID, branch
	}
	sessions, err := b.deps.Sessions.ListRunning(call.TaskID)
	if err != nil {
		return agentmcp.MessageResult{}, err
	}
	var targets []model.AdeSession
	if to != mailUser {
		if targets = mailTargets(sessions, to); to != mailOrchestrator && len(targets) == 0 {
			names := []string{mailOrchestrator, mailUser}
			for _, rec := range sessions {
				if n := sessionName(rec); !slices.Contains(names, n) {
					names = append(names, n)
				}
			}
			return agentmcp.MessageResult{}, agentmcp.ToolError(fmt.Sprintf("no agent named %q on this task. Recipients: %s.", to, strings.Join(names, ", ")))
		}
	}
	delivered, err := b.postMessage(call.TaskID, b.actorOf(call), to, d, targets)
	if err != nil {
		return agentmcp.MessageResult{}, err
	}
	res := agentmcp.MessageResult{Delivered: delivered}
	if len(res.Delivered) == 0 && to != mailUser {
		res.Queued = []string{to}
	}
	return res, nil
}

// postMessage logs a message event to `to` (d carries its text and any FinishOf) and wakes the TUI
// targets; it returns their names. The caller holds the task mutex.
func (b *TaskBoard) postMessage(taskID string, a eventActor, to string, d eventData, targets []model.AdeSession) ([]string, error) {
	d.From, d.To = cmpNonEmpty(a.name, a.role), to
	ev, err := newEvent(taskID, adewire.EventMessage, a, d, b.deps.Now().UnixMilli())
	if err != nil {
		return nil, err
	}
	if to == mailUser {
		ev.DeliveredAt = ev.At
	}
	if err := b.deps.Tasks.AppendEvent(ev); err != nil {
		return nil, err
	}
	b.notifyBoardWith(taskChanged(taskID))
	var delivered []string
	for _, rec := range targets {
		if rec.Mode == model.AdeSessionModeTUI {
			delivered = append(delivered, sessionName(rec))
			b.deliverIfIdle(rec)
		}
	}
	return delivered, nil
}

// deliverIfIdle pastes the session's queued messages now when its turn is idle; a busy session gets
// them at its next turn end.
func (b *TaskBoard) deliverIfIdle(rec model.AdeSession) {
	if tr, err := b.tracker(); err == nil && tr.Idle(rec.ID) {
		b.pasteMail(tr, rec)
	}
}

// OnTurnEnd is Tracker.OnTurnEnd's target: it pastes the session's queued messages without holding
// up the hook that reported the turn end.
func (b *TaskBoard) OnTurnEnd(recordID string) {
	b.scheduleSessionRepos(recordID, "stop")
	b.endShells(recordID, false)
	if !b.track() {
		return
	}
	go func() {
		defer b.untrack()
		b.flushSessionFiles(recordID, true) // providers with no answerable stop
		b.deliverMail(recordID)
	}()
}

// deliverMail pastes the queued messages of one session.
func (b *TaskBoard) deliverMail(recordID string) {
	rec, err := b.deps.Sessions.Get(recordID)
	if err != nil || rec == nil || rec.Mode != model.AdeSessionModeTUI {
		return
	}
	tr, err := b.tracker()
	if err != nil {
		return
	}
	mu := b.taskMu(rec.TaskID)
	mu.Lock()
	defer mu.Unlock()
	b.pasteMail(tr, *rec)
}

// pasteMail sends every undelivered message for the session as one paste, oldest first, then marks
// them delivered; the task mutex is held.
func (b *TaskBoard) pasteMail(tr *Tracker, rec model.AdeSession) {
	var rows []model.AdeTaskEvent
	for _, to := range mailNames(rec) {
		got, err := b.deps.Tasks.UndeliveredMessages(rec.TaskID, to)
		if err != nil {
			slog.Warn("ade: read mailbox", "scope", "ade", "task", rec.TaskID, "err", err)
			return
		}
		rows = append(rows, got...)
	}
	if len(rows) == 0 {
		return
	}
	slices.SortStableFunc(rows, func(x, y model.AdeTaskEvent) int { return int(x.At - y.At) })
	mail, msgIDs := b.mailText(rows)
	if err := tr.Send(rec.ID, mail); err != nil {
		return // the session ended; the messages stay queued
	}
	if err := b.deps.Tasks.MarkDelivered(msgIDs, b.deps.Now().UnixMilli()); err != nil {
		slog.Warn("ade: mark mail delivered", "scope", "ade", "task", rec.TaskID, "err", err)
		return
	}
	b.notifyBoardWith(taskChanged(rec.TaskID))
}

// mailText renders messages as one delivery paste and returns their ids.
func (b *TaskBoard) mailText(rows []model.AdeTaskEvent) (string, []string) {
	vars := llmprompts.MailboxVars{Messages: make([]llmprompts.MailMessage, len(rows))}
	msgIDs := make([]string, len(rows))
	for i, r := range rows {
		ev := decodeEvent(r)
		vars.Messages[i] = llmprompts.MailMessage{From: ev.From, Text: ev.Text}
		msgIDs[i] = r.ID
	}
	return llmprompts.AdeMailboxDelivery.Text(b.prompts(), vars), msgIDs
}

// withWaitingMail appends the orchestrator's undelivered messages, oldest first, to a new
// orchestrator's first message and returns their ids; Compose marks them delivered once the launch
// records. The launch goes into one command line, so only the messages that keep it within
// agentmcp.MaxLaunchQuotedBytes quoted fold in; the rest stay queued for OnTurnEnd.
func (b *TaskBoard) withWaitingMail(taskID, message string) (string, []string) {
	rows, err := b.deps.Tasks.UndeliveredMessages(taskID, mailOrchestrator)
	if err != nil || len(rows) == 0 {
		return message, nil
	}
	head := strings.TrimRight(message, "\n")
	if head != "" {
		head += "\n\n"
	}
	// The text only grows with each message: binary search the longest prefix that fits.
	fits := func(n int) bool { m, _ := b.mailText(rows[:n]); return agentmcp.LaunchMessageFits(head + m) }
	n := sort.Search(len(rows), func(i int) bool { return !fits(i + 1) })
	if n == 0 {
		return message, nil
	}
	mail, ids := b.mailText(rows[:n])
	return head + mail, ids
}

// OnTUIMail is Tracker.OnMail's target: messages folded into a launch count delivered once it
// composed, and queued again when the launch is aborted. An expired launch never composes and
// leaves them queued.
func (b *TaskBoard) OnTUIMail(taskID string, msgIDs []string, delivered bool) {
	if len(msgIDs) == 0 {
		return
	}
	var err error
	if delivered {
		err = b.deps.Tasks.MarkDelivered(msgIDs, b.deps.Now().UnixMilli())
	} else {
		err = b.deps.Tasks.MarkUndelivered(msgIDs)
	}
	if err != nil {
		slog.Warn("ade: update mail delivery", "scope", "ade", "task", taskID, "err", err)
		return
	}
	b.notifyBoardWith(taskChanged(taskID))
}

// mailNames are the recipients a session answers to.
func mailNames(rec model.AdeSession) []string {
	names := []string{sessionName(rec)}
	if orchestratorSession(rec) {
		names = append(names, mailOrchestrator)
	}
	return names
}
