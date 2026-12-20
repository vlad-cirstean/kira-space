package model

// AdeEventKind* are ade_task_events.kind values the timeline stores; the column has no CHECK.
const (
	AdeEventStepsSet     = "steps.set"
	AdeEventStepEnter    = "step.enter"
	AdeEventStepGoto     = "step.goto"
	AdeEventStepFinish   = "step.finish"
	AdeEventWorkflowPick = "workflow.pick"
	AdeEventStatusSet    = "status.set"
	AdeEventWaitingSet   = "waiting.set"
	AdeEventMessage      = "message"
	AdeEventStopReminder = "stop.reminder"
	AdeEventAutoAccept   = "auto.accept"
	AdeEventKindChange   = "kind.change"
	AdeEventPush         = "push"
	// Kira-observed events: session facts from hooks and launch bookkeeping, tracked change request
	// transitions.
	AdeEventSessionStart    = "session.start"
	AdeEventSessionEnd      = "session.end"
	AdeEventSessionFinished = "session.finished"
	AdeEventSessionInput    = "session.input"
	AdeEventSessionCompact  = "session.compact"
	AdeEventReminderSent    = "reminder.sent"
	AdeEventPROpen          = "pr.open"
	AdeEventPRMerge         = "pr.merge"
	AdeEventPRChange        = "pr.change"
	AdeEventCIChange        = "ci.change"
	// AdeEventSandboxDenied is a sandbox refusal; the owner's sandbox change or acknowledgement
	// (by a user actor) clears it.
	AdeEventSandboxDenied = "sandbox.denied"
	AdeEventSandboxSet    = "sandbox.set"
	AdeEventSandboxAck    = "sandbox.ack"
)

// AdeOutcome* are a step.finish event's outcome values.
const (
	AdeOutcomeDone    = "done"
	AdeOutcomeFailed  = "failed"
	AdeOutcomeSkipped = "skipped"
)

// AdeActorRole* name who wrote a timeline event.
const (
	AdeActorOrchestrator = "orchestrator"
	AdeActorStep         = "step"
	AdeActorUser         = "user"
	AdeActorKira         = "kira"
)

// AdeTaskEvent is one ade_task_events row. Data holds the kind's fields as a JSON object.
type AdeTaskEvent struct {
	ID           string
	TaskID       string
	At           int64
	Kind         string
	ActorRole    string
	ActorSession string
	ActorName    string
	Data         string
	// DeliveredAt is set on a message once it is pasted to its recipient (0 until then).
	DeliveredAt int64
}

// AdeWaiting is a waiting line: the newest waiting.set (or legacy status.set) event's text and
// writer.
type AdeWaiting struct{ WaitingOn, ByRole, BySession, ByName string }

// AdeWaitingOnMax is the limit of a waiting line, in runes.
const AdeWaitingOnMax = 40
