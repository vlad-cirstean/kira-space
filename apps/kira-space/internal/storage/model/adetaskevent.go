package model

// AdeEventKind* are ade_task_events.kind values the timeline stores; the column has no CHECK.
const (
	AdeEventStepsSet     = "steps.set"
	AdeEventStepEnter    = "step.enter"
	AdeEventStepGoto     = "step.goto"
	AdeEventStepFinish   = "step.finish"
	AdeEventWorkflowPick = "workflow.pick"
	AdeEventStatusSet    = "status.set"
	AdeEventMessage      = "message"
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
