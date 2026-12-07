package model

import (
	"sort"
	"strings"
)

// AdeHandover* mirror ade_task_handovers' CHECK values.
const (
	AdeHandoverSourceAgent = "agent"
	AdeHandoverSourceRun   = "run"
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
	// TargetBranchID is the run branch of an open draft when the step has several; "" otherwise.
	TargetBranchID string
}

// JoinDrafts is one stage's open drafts as one text: a lone draft unchanged, else the untargeted
// draft first, then one "## <label>" section per target in label order. The TS twin is
// joinDrafts in ade/v2/board.
func JoinDrafts(drafts []AdeHandover, label func(branchID string) string) string {
	if len(drafts) == 1 {
		return drafts[0].Body
	}
	sorted := append([]AdeHandover(nil), drafts...)
	name := func(d AdeHandover) string {
		if l := label(d.TargetBranchID); l != "" {
			return l
		}
		return d.TargetBranchID
	}
	sort.SliceStable(sorted, func(i, j int) bool {
		a, b := sorted[i], sorted[j]
		if (a.TargetBranchID == "") != (b.TargetBranchID == "") {
			return a.TargetBranchID == ""
		}
		if na, nb := name(a), name(b); na != nb {
			return na < nb
		}
		return a.ID < b.ID
	})
	parts := make([]string, len(sorted))
	for i, d := range sorted {
		body := strings.TrimSpace(d.Body)
		if d.TargetBranchID != "" {
			body = "## " + name(d) + "\n\n" + body
		}
		parts[i] = body
	}
	return strings.Join(parts, "\n\n")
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
