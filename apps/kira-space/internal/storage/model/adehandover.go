package model

import ()

// AdeHandover* mirror ade_task_handovers' CHECK values.
const (
	AdeHandoverSourceAgent = "agent"
	AdeHandoverSourceUser  = "user"
	// Source kinds: Orchestrator is a child's brief, Pass starts an orchestrator pass, Child
	// mirrors a finished child's handover.
	AdeHandoverSourceOrchestrator = "orchestrator"
	AdeHandoverSourcePass         = "pass"
	AdeHandoverSourceChild        = "child"
	AdeHandoverDraft              = "draft"
	AdeHandoverHanded             = "handed"
	AdeHandoverNote               = "note"
)

// AdeHandover is one row of ade_task_handovers: the text one stage leaves for the next.
type AdeHandover struct {
	ID           string
	TaskID       string
	FromStepID   string
	FromStepName string
	ToStepID     string
	ToStepName   string
	Body         string
	Source       string
	State        string
	Finished     bool
	Dismissed    bool
	Edited       bool
	CreatedAt    int64
	UpdatedAt    int64
	// SessionID is the Kira session that wrote the row; "" for a user or old row.
	SessionID string
	// FromTaskID is the child task a mirrored row (source child) copies; "" otherwise.
	FromTaskID string
	// FromTaskTitle is that child's title, filled only by AdeTaskRepo.Handovers and HandoverPage.
	FromTaskTitle string
	// RelPath is the task-folder file holding the body; "" before it is written.
	RelPath string
}

// AdeHandoff turns FromStepID's open draft into a handed row, in the transaction that moves the
// task.
type AdeHandoff struct {
	ID           string
	FromStepID   string
	FromStepName string
	ToStepID     string
	ToStepName   string
	Notes        *string
	Source       string
	// SessionID is the session behind a run row; a promoted draft keeps its own.
	SessionID string
	// DraftLabels names each target branch of the stage's drafts, for the joined text.
	DraftLabels map[string]string
	Now         int64
}
