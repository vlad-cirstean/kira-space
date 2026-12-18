package ade

import (
	"log/slog"
	"time"

	"github.com/jellydator/ttlcache/v3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// sessionfacts.go: what Kira observes of a session (hooks, launch and stop bookkeeping) becomes a
// timeline event with actor kira. The tracker emits facts outside its lock; Tracker.Stop runs under
// the task mutex (closeTUILocked), so facts never write inline: one ordered queue and one worker.

// SessionFactKind says what the tracker observed.
type SessionFactKind string

const (
	FactStarted  SessionFactKind = "started"
	FactFinished SessionFactKind = "finished"
	FactInput    SessionFactKind = "input"
	FactCompact  SessionFactKind = "compact"
	FactEnded    SessionFactKind = "ended"
)

// SessionFact is one tracker observation of a record.
type SessionFact struct {
	Kind     SessionFactKind
	RecordID string
	// Tool is the record's last tool; Ended is closed, exited or crashed with Code on a crash;
	// Reminder is "compact" when the compact text went to the agent; Resumed marks a resumed start.
	Tool, Ended, Reminder string
	Code                  int
	Resumed               bool
}

const (
	factQueueSize = 256
	// factGap is the minimum time between two events of one kind for one record.
	factGap = 60 * time.Second
	// maxFactEvents caps finished, input and compact events per record; its end resets the count.
	maxFactEvents = 50
	factGapCap    = 1024
)

// factItem is one queued write: a session fact or a gate-on stop reminder.
type factItem struct {
	fact     SessionFact
	reminder *stopResult
	recordID string
	// settled, when set, makes the item a barrier: the worker closes it and writes nothing.
	settled chan struct{}
}

// OnFact is Tracker.SetFactHandler's target: queue the fact; a full queue drops it.
func (b *TaskBoard) OnFact(f SessionFact) {
	b.queueFact(factItem{fact: f, recordID: f.RecordID})
}

func (b *TaskBoard) queueFact(it factItem) {
	if !b.track() {
		return
	}
	select {
	case b.factQ <- it:
	default:
		slog.Warn("ade: session fact queue full, dropped", "scope", "ade", "recordId", it.recordID)
		b.untrack()
	}
}

// SettleFacts returns once every fact queued before it is written; a closed board returns at once.
func (b *TaskBoard) SettleFacts() {
	if !b.track() {
		return
	}
	done := make(chan struct{})
	select {
	case b.factQ <- factItem{settled: done}:
	case <-b.ctx.Done():
		b.untrack()
		return
	}
	select {
	case <-done:
	case <-b.ctx.Done():
	}
}

// factWorker writes queued facts in order; Close ends it after the queue drained.
func (b *TaskBoard) factWorker() {
	for it := range b.factQ {
		if it.settled != nil {
			close(it.settled)
		} else {
			b.writeFactItem(it)
		}
		b.untrack()
	}
}

func newFactGap() *ttlcache.Cache[string, struct{}] {
	return ttlcache.New(ttlcache.WithCapacity[string, struct{}](factGapCap), ttlcache.WithTTL[string, struct{}](factGap))
}

var factEventKind = map[SessionFactKind]string{
	FactStarted:  model.AdeEventSessionStart,
	FactFinished: model.AdeEventSessionFinished,
	FactInput:    model.AdeEventSessionInput,
	FactCompact:  model.AdeEventSessionCompact,
	FactEnded:    model.AdeEventSessionEnd,
}

func (b *TaskBoard) writeFactItem(it factItem) {
	rec, err := b.deps.Sessions.Get(it.recordID)
	if err != nil || rec == nil || rec.TaskID == "" {
		return
	}
	a := eventActor{role: model.AdeActorKira, session: rec.ID}
	if it.reminder != nil {
		if b.factGapHit(rec.ID, model.AdeEventReminderSent) {
			return
		}
		d := eventData{Agent: rec.Name, Step: it.reminder.step, Reminder: it.reminder.kind}
		b.appendKiraEvent(rec.TaskID, model.AdeEventReminderSent, a, d, func(p adewire.TimelineEvent) bool {
			return p.Actor.SessionID == rec.ID && p.Step == d.Step && p.Reminder == d.Reminder
		})
		return
	}
	f := it.fact
	kind := factEventKind[f.Kind]
	var repeats func(adewire.TimelineEvent) bool
	switch f.Kind {
	case FactFinished, FactInput, FactCompact:
		if b.factGapHit(rec.ID, kind) {
			return
		}
		if b.factCount[rec.ID] >= maxFactEvents {
			return
		}
		b.factCount[rec.ID]++
		repeats = func(p adewire.TimelineEvent) bool { return p.Actor.SessionID == rec.ID }
	case FactEnded:
		delete(b.factCount, rec.ID)
	}
	d := eventData{Agent: rec.Name, Tool: f.Tool, Resumed: f.Resumed, Ended: f.Ended, Code: f.Code, Reminder: f.Reminder}
	b.appendKiraEvent(rec.TaskID, kind, a, d, repeats)
}

// factGapHit reports a repeat within factGap and otherwise starts the gap.
func (b *TaskBoard) factGapHit(recordID, kind string) bool {
	key := recordID + "|" + kind
	if b.factSeen.Get(key) != nil {
		return true
	}
	b.factSeen.Set(key, struct{}{}, ttlcache.DefaultTTL)
	return false
}

// appendKiraEvent writes a Kira-observed event. With repeats set it skips the event when the task's
// newest event has the same kind and repeats says it is the same observation.
func (b *TaskBoard) appendKiraEvent(taskID, kind string, a eventActor, d eventData, repeats func(prev adewire.TimelineEvent) bool) {
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	if repeats != nil {
		if last, ok, err := b.deps.Tasks.LatestEvent(taskID); err == nil && ok && last.Kind == kind && repeats(decodeEvent(last)) {
			return
		}
	}
	if err := b.appendEvent(taskID, kind, a, d); err != nil {
		slog.Warn("ade: kira event", "scope", "ade", "task", taskID, "kind", kind, "err", err)
	}
}
