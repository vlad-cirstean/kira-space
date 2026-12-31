package ade

import (
	"log/slog"
	"slices"
	"sort"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// receipt.go: a mailbox message is sent when its paste is written and delivered only when the agent
// reports a prompt holding the paste's ref. A paste without a ref (an agent whose events carry no
// prompt, or a template without one) is confirmed by the next turn activity.

const (
	// mailUnconfirmedAfter is how long a sent message waits for its receipt before it shows as not
	// confirmed and may be pasted once more.
	mailUnconfirmedAfter = 15 * time.Second
	// mailMaxTries bounds pastes of one message in one session.
	mailMaxTries = 2
	// mailReleaseDelay lets the prompt of a line the owner just submitted reach Kira before held
	// mail goes out.
	mailReleaseDelay = time.Second
	mailRefLen       = 10
)

// mailState is what Kira remembers about pastes; memory only, so a restart allows one more paste.
type mailState struct {
	// tries counts pastes per message id.
	tries map[string]int
	// weak holds, per task, the sent message ids that turn activity confirms; a task with none has
	// no entry.
	weak map[string]map[string]bool
}

// dropWeak forgets ids as waiting for turn activity; mailMu held.
func (m *mailState) dropWeak(taskID string, ids []string) {
	for _, id := range ids {
		delete(m.weak[taskID], id)
	}
	if len(m.weak[taskID]) == 0 {
		delete(m.weak, taskID)
	}
}

// delivered forgets what is remembered about received messages.
func (b *TaskBoard) delivered(taskID string, ids []string) {
	b.mailMu.Lock()
	defer b.mailMu.Unlock()
	for _, id := range ids {
		delete(b.mail.tries, id)
	}
	b.mail.dropWeak(taskID, ids)
}

func newMailRef() string { return ids.Token(mailRefLen) }

// mailText renders messages as one delivery paste ending with ref, and returns their ids.
func (b *TaskBoard) mailText(rows []model.AdeTaskEvent, ref string) (string, []string) {
	vars := llmprompts.MailboxVars{Messages: make([]llmprompts.MailMessage, len(rows)), Ref: ref}
	msgIDs := make([]string, len(rows))
	for i, r := range rows {
		ev := decodeEvent(r)
		vars.Messages[i] = llmprompts.MailMessage{From: oneLine(ev.From), Kind: senderKind(ev), Text: indentHeaders(ev.Text)}
		msgIDs[i] = r.ID
	}
	return llmprompts.AdeMailboxDelivery.Text(b.prompts(), vars), msgIDs
}

// senderKind labels a message by its actor, never by its text. A forwarded step finish is Kira's.
func senderKind(ev adewire.TimelineEvent) string {
	switch {
	case ev.Actor.Role == model.AdeActorKira || ev.FinishOf != "":
		return llmprompts.MailFromKira
	case ev.Actor.Role == model.AdeActorUser:
		return llmprompts.MailFromUser
	}
	return llmprompts.MailFromAgent
}

func oneLine(s string) string { return strings.Join(strings.Fields(s), " ") }

// indentHeaders indents each line that reads as a delivery header or ref, so a message cannot
// fake a sender or another message's receipt.
func indentHeaders(text string) string {
	lines := strings.Split(normalizeMessage(text), "\n")
	for i, l := range lines {
		t := strings.TrimSpace(l)
		if strings.HasPrefix(t, "Message from ") || strings.HasPrefix(t, "[kira-mail") {
			lines[i] = "  " + l
		}
	}
	return strings.Join(lines, "\n")
}

// receiptRef is the ref to store for a paste: "" when nothing can report it back, so turn activity
// confirms the paste instead.
func receiptRef(provider harness.Provider, mail, ref string) string {
	if harness.EchoesPrompt(provider) && slices.Contains(harness.MailRefs(mail), ref) {
		return ref
	}
	return ""
}

// pasteMail sends the session's queued messages as one paste, oldest first; the task mutex is held.
// With retry, at a turn end, a message not confirmed in time goes once more. Unsent text of the
// owner on the input line holds everything.
func (b *TaskBoard) pasteMail(tr *Tracker, rec model.AdeSession, retry bool) {
	if tr.DraftHeld(rec.ID) {
		return
	}
	now := b.deps.Now().UnixMilli()
	var rows []model.AdeTaskEvent
	for _, to := range mailNames(rec) {
		got, err := b.deps.Tasks.UndeliveredMessages(rec.TaskID, to)
		if err != nil {
			slog.Warn("ade: read mailbox", "scope", "ade", "task", rec.TaskID, "err", err)
			return
		}
		for _, r := range got {
			if r.SentAt == 0 || retry && now-r.SentAt >= mailUnconfirmedAfter.Milliseconds() && b.triesOf(r) < mailMaxTries {
				rows = append(rows, r)
			}
		}
	}
	if len(rows) == 0 {
		return
	}
	provider, err := b.agentFor(rec.Provider)
	if err != nil {
		slog.Warn("ade: mail provider", "scope", "ade", "task", rec.TaskID, "err", err)
		return
	}
	slices.SortStableFunc(rows, func(x, y model.AdeTaskEvent) int { return int(x.At - y.At) })
	ref := newMailRef()
	mail, msgIDs := b.mailText(rows, ref)
	// Stamped before the write: the receipt can arrive while the write is still going.
	if !b.markSent(rec.TaskID, msgIDs, rows, receiptRef(provider, mail, ref)) {
		return
	}
	if err := tr.Send(rec.ID, mail); err != nil {
		// The session ended; the messages queue again.
		b.unsend(rec.TaskID, msgIDs)
		return
	}
	b.notifyBoardWith(taskChanged(rec.TaskID))
}

// triesOf is how often a sent message was pasted; one sent before a restart counts once.
func (b *TaskBoard) triesOf(r model.AdeTaskEvent) int {
	b.mailMu.Lock()
	defer b.mailMu.Unlock()
	return max(b.mail.tries[r.ID], 1)
}

// markSent stamps the messages pasted under ref, counts the paste and schedules the board push that
// shows them as not confirmed.
func (b *TaskBoard) markSent(taskID string, ids []string, rows []model.AdeTaskEvent, ref string) bool {
	if err := b.deps.Tasks.MarkSent(ids, b.deps.Now().UnixMilli(), ref); err != nil {
		slog.Warn("ade: mark mail sent", "scope", "ade", "task", taskID, "err", err)
		return false
	}
	b.mailMu.Lock()
	// One pasted before a restart has no count left: it counts once.
	for _, r := range rows {
		if r.SentAt > 0 {
			b.mail.tries[r.ID] = max(b.mail.tries[r.ID], 1)
		} else {
			delete(b.mail.tries, r.ID)
		}
	}
	for _, id := range ids {
		b.mail.tries[id]++
	}
	switch {
	case ref != "":
		b.mail.dropWeak(taskID, ids)
	case len(ids) > 0:
		if b.mail.weak[taskID] == nil {
			b.mail.weak[taskID] = map[string]bool{}
		}
		for _, id := range ids {
			b.mail.weak[taskID][id] = true
		}
	}
	b.mailMu.Unlock()
	b.after(mailUnconfirmedAfter, func() { b.notifyBoardWith(taskChanged(taskID)) })
	return true
}

// unsend puts messages back in the queue.
func (b *TaskBoard) unsend(taskID string, ids []string) {
	if err := b.deps.Tasks.MarkUnsent(ids); err != nil {
		slog.Warn("ade: requeue mail", "scope", "ade", "task", taskID, "err", err)
		return
	}
	b.mailMu.Lock()
	for _, id := range ids {
		delete(b.mail.tries, id)
	}
	b.mail.dropWeak(taskID, ids)
	b.mailMu.Unlock()
	b.notifyBoardWith(taskChanged(taskID))
}

// requeueSent queues again what was sent to the names a new launch answers to and never confirmed:
// the session it was pasted into is gone. The task mutex is held.
func (b *TaskBoard) requeueSent(taskID string, names ...string) {
	var ids []string
	for _, to := range names {
		rows, err := b.deps.Tasks.UndeliveredMessages(taskID, to)
		if err != nil {
			slog.Warn("ade: read mailbox", "scope", "ade", "task", taskID, "err", err)
			return
		}
		for _, r := range rows {
			if r.SentAt > 0 {
				ids = append(ids, r.ID)
			}
		}
	}
	if len(ids) > 0 {
		b.unsend(taskID, ids)
	}
}

// OnReceipt is Tracker.OnReceipt's target: a prompt delivers the messages whose ref it holds, and
// any turn activity delivers a session's messages sent without a ref.
func (b *TaskBoard) OnReceipt(recordID string, ev harness.AgentEvent) {
	b.mailMu.Lock()
	weak := len(b.mail.weak) > 0
	b.mailMu.Unlock()
	prompted := ev.Event == harness.EventPrompt && len(ev.MailRefs) > 0
	// Tool starts are frequent: they read the store only while a ref-less paste waits.
	if ev.Event == harness.EventToolStart && !weak {
		return
	}
	rec, err := b.deps.Sessions.Get(recordID)
	if err != nil || rec == nil || rec.Mode != model.AdeSessionModeTUI || rec.TaskID == "" {
		return
	}
	if ev.Event == harness.EventToolStart {
		b.mailMu.Lock()
		weak = b.mail.weak[rec.TaskID] != nil
		b.mailMu.Unlock()
		if !weak {
			return
		}
	}
	now := b.deps.Now().UnixMilli()
	changed := false
	if prompted {
		got, err := b.deps.Tasks.DeliverRefs(rec.TaskID, ev.MailRefs, now)
		if err != nil {
			slog.Warn("ade: mail receipt", "scope", "ade", "task", rec.TaskID, "err", err)
		}
		b.delivered(rec.TaskID, got)
		changed = len(got) > 0
	}
	var ids []string
	for _, to := range mailNames(*rec) {
		rows, err := b.deps.Tasks.UndeliveredMessages(rec.TaskID, to)
		if err != nil {
			slog.Warn("ade: read mailbox", "scope", "ade", "task", rec.TaskID, "err", err)
			return
		}
		for _, r := range rows {
			if r.SentAt > 0 && r.MailRef == "" {
				ids = append(ids, r.ID)
			}
		}
	}
	if len(ids) > 0 {
		if err := b.deps.Tasks.MarkDelivered(ids, now); err != nil {
			slog.Warn("ade: mark mail delivered", "scope", "ade", "task", rec.TaskID, "err", err)
		} else {
			b.delivered(rec.TaskID, ids)
			changed = true
		}
	}
	if changed {
		b.notifyBoardWith(taskChanged(rec.TaskID))
	}
}

// OnDraft is Tracker.OnDraft's target: held mail shows as waiting, and goes out once the line
// clears and the session is idle. It runs on the input path, so the work is off it.
func (b *TaskBoard) OnDraft(recordID string, held bool) {
	if !b.track() {
		return
	}
	go func() {
		defer b.untrack()
		rec, err := b.deps.Sessions.Get(recordID)
		if err != nil || rec == nil || rec.Mode != model.AdeSessionModeTUI || !b.hasPendingMail(*rec) {
			return
		}
		b.notifyBoardWith(taskChanged(rec.TaskID))
		if held {
			return
		}
		b.after(mailReleaseDelay, func() {
			mu := b.taskMu(rec.TaskID)
			mu.Lock()
			defer mu.Unlock()
			b.deliverIfIdle(*rec)
		})
	}()
}

// after runs fn once, delay from now, unless the board closed by then.
func (b *TaskBoard) after(delay time.Duration, fn func()) {
	fileservice.NewDebouncer(delay, 0, func() { b.runTracked(fn) }).Schedule()
}

func (b *TaskBoard) hasPendingMail(rec model.AdeSession) bool {
	for _, to := range mailNames(rec) {
		if rows, err := b.deps.Tasks.UndeliveredMessages(rec.TaskID, to); err == nil && len(rows) > 0 {
			return true
		}
	}
	return false
}

// withWaitingMail appends the orchestrator's queued messages, oldest first, to a new
// orchestrator's first message and returns their ids and the ref to record; Compose marks them
// sent once the launch records. The launch goes into one command line, so only the messages that
// keep it within agentmcp.MaxLaunchQuotedBytes quoted fold in; the rest stay queued for
// OnTurnEnd.
func (b *TaskBoard) withWaitingMail(provider harness.Provider, taskID, message string) (string, []string, string) {
	rows, err := b.deps.Tasks.UndeliveredMessages(taskID, mailOrchestrator)
	rows = slices.DeleteFunc(rows, func(r model.AdeTaskEvent) bool { return r.SentAt > 0 })
	if err != nil || len(rows) == 0 {
		return message, nil, ""
	}
	head := strings.TrimRight(message, "\n")
	if head != "" {
		head += "\n\n"
	}
	ref := newMailRef()
	// The text only grows with each message: binary search the longest prefix that fits.
	fits := func(n int) bool { m, _ := b.mailText(rows[:n], ref); return agentmcp.LaunchMessageFits(head + m) }
	n := sort.Search(len(rows), func(i int) bool { return !fits(i + 1) })
	if n == 0 {
		return message, nil, ""
	}
	mail, ids := b.mailText(rows[:n], ref)
	return head + mail, ids, receiptRef(provider, mail, ref)
}

// OnTUIMail is Tracker.OnMail's target: messages folded into a launch count sent once it composed,
// and queue again when the launch is aborted. An expired launch never composes and leaves them
// queued.
func (b *TaskBoard) OnTUIMail(taskID string, msgIDs []string, ref string, composed bool) {
	switch {
	case len(msgIDs) == 0:
	case !composed:
		b.unsend(taskID, msgIDs)
	case b.markSent(taskID, msgIDs, nil, ref):
		b.notifyBoardWith(taskChanged(taskID))
	}
}

// mailStates sets each message's delivery state on the timeline and the title of the task another
// one came from. The task mutex is not needed: it reads the tracker and the rows.
func (b *TaskBoard) mailStates(taskID string, events []adewire.TimelineEvent) {
	now := b.deps.Now().UnixMilli()
	var held map[string]bool
	for i := range events {
		ev := &events[i]
		if ev.Kind != adewire.EventMessage {
			continue
		}
		switch {
		case ev.DeliveredAt > 0:
			ev.MailState = adewire.MailDelivered
		case ev.SentAt > 0 && now-ev.SentAt >= mailUnconfirmedAfter.Milliseconds():
			ev.MailState = adewire.MailUnconfirmed
		case ev.SentAt > 0:
			ev.MailState = adewire.MailSent
		default:
			if held == nil {
				held = b.heldNames(taskID)
			}
			ev.MailState = adewire.MailQueued
			if held[ev.To] {
				ev.MailState = adewire.MailHeld
			}
		}
	}
}

// heldNames are the recipients whose running session has unsent owner text.
func (b *TaskBoard) heldNames(taskID string) map[string]bool {
	out := map[string]bool{}
	tr, err := b.tracker()
	if err != nil || b.deps.Sessions == nil {
		return out
	}
	sessions, err := b.deps.Sessions.ListRunning(taskID)
	if err != nil {
		return out
	}
	for _, rec := range sessions {
		if rec.Mode == model.AdeSessionModeTUI && tr.DraftHeld(rec.ID) {
			for _, n := range mailNames(rec) {
				out[n] = true
			}
		}
	}
	return out
}
