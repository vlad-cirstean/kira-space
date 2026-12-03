package model

import (
	"fmt"
	"regexp"
	"slices"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/internal/palette"
	"github.com/kirathecat/kira-studio/internal/runoutcome"
)

// AdeTaskKind* are ade_tasks.kind's CHECK values; AdeBranchKind* (below) are the branch kinds.
const (
	AdeTaskKindTask   = "task"
	AdeTaskKindReview = "review"
	AdeTaskKindParked = "parked"
	// AdeTaskKindOrchestrator is a task that runs a workflow and spawns child tasks.
	AdeTaskKindOrchestrator = "orchestrator"
)

// ValidAdeTaskKind mirrors ade_tasks.kind's CHECK.
func ValidAdeTaskKind(v string) bool {
	return v == AdeTaskKindTask || v == AdeTaskKindReview || v == AdeTaskKindParked || v == AdeTaskKindOrchestrator
}

// IsWorkKind reports a kind that runs workflow steps: task or orchestrator (not review or parked).
func IsWorkKind(kind string) bool {
	return kind == AdeTaskKindTask || kind == AdeTaskKindOrchestrator
}

// AdeRunState* mirror ade_runs.state's CHECK; AdeSetupState* mirror ade_worktree_setup.state's.
const (
	AdeSetupRunning = "running"
	AdeSetupReady   = "ready"
	AdeSetupFailed  = "failed"
)

// AdeTask is one ade_tasks row; EntryStepID is the last entered step ("done" or "").
type AdeTask struct {
	ID           string
	Kind         string
	Title        string
	Owner        string
	JiraKey      string
	JiraURL      string
	HostURL      string
	WorkflowID   string
	EntryStepID  string
	SinceJSON    string
	WorkflowJSON string
	WorkflowHash string
	Est          string
	Color        int // slot 0-9
	CreatedAt    int64
	ArchivedAt   *int64
	// ParentID is the spawning orchestrator; "" otherwise.
	ParentID string
	// StatusBy says who set StatusID (AdeStatusBy*); StatusStep is the step the engine last applied
	// ("done", "" unstarted).
	StatusID   string
	StatusBy   string
	StatusStep string
}

// Validate asserts what no SQL constraint covers.
func (t AdeTask) Validate() error {
	if t.ID == "" {
		return fmt.Errorf("model: ade task: id is required")
	}
	if !ValidAdeTaskKind(t.Kind) {
		return fmt.Errorf("model: ade task %q: invalid kind %q", t.ID, t.Kind)
	}
	return nil
}

// AdeTaskPatch holds only the leaves the caller changes; nil = unchanged.
type AdeTaskPatch struct {
	Title   *string
	JiraKey *string
	JiraURL *string
	HostURL *string
	Est     *string
	Color   *int
	Kind    *string
	// StatusID moves the task to that status by hand (status_by = user).
	StatusID *string
}

// AdeTaskBranch is one row of ade_task_branches; Name "" means not created yet.
type AdeTaskBranch struct {
	ID         string
	TaskID     string
	CodeRepoID string
	Name       string
	Kind       string
	Base       string
	// BaseBranchID is the live planner branch this stacks on ("" = none); Base holds its name.
	BaseBranchID string
	// BasePendingFrom is the previous base's display name while a Change base awaits a verified
	// rebase.
	BasePendingFrom string
	QueuedAfter     string
	Position        int
	HadCommits      bool
	// RecountCommits marks a had_commits counted against main on an upgraded row; the next board
	// build recounts it.
	RecountCommits bool
	AddedAt        int64
	MergedAt       *int64
	// MergedTip is the branch tip MergedAt was recorded at ("" = none).
	MergedTip  string
	ArchivedAt *int64
	Origin     string
	// ChangeRequest is the PR recorded at archive; nil = none recorded.
	ChangeRequest *AdeChangeRequest
	// ReviewCommentsJSON holds review comments moved off the branch at archive or detach.
	ReviewCommentsJSON string
	// WorktreeDir is the reserved worktree folder (wt_<id>) under <home>/kira-space-wts/<repo>; ""
	// until needed.
	WorktreeDir string
	// Adopted marks a row sharing a branch name another live row owns; the owner has Adopted false.
	Adopted bool
}

// AdeChangeRequest is a pull or merge request stored on a branch row.
type AdeChangeRequest struct {
	Number int
	Title  string
	State  string
	URL    string
}

// AdeBranchOriginAgent marks a branch an agent declared or named.
const AdeBranchOriginAgent = "agent"

// Validate asserts what no SQL constraint covers.
func (b AdeTaskBranch) Validate() error {
	if b.ID == "" || b.TaskID == "" || b.CodeRepoID == "" {
		return fmt.Errorf("model: ade task branch: id, taskId and codeRepoId are required")
	}
	if !ValidAdeBranchKind(b.Kind) {
		return fmt.Errorf("model: ade task branch %q: invalid kind %q", b.ID, b.Kind)
	}
	return nil
}

// AdeTaskPlanRow is one ade_task_plan row; nil Day = Later, or Backlog when set.
type AdeTaskPlanRow struct {
	TaskID   string
	Day      *string
	Position int
	Backlog  bool
}

// AdeRun is one row of ade_runs.
type AdeRun struct {
	ID         string
	TaskID     string
	StepID     string
	BranchID   string
	Attempt    int
	State      string
	Loops      int
	Note       string
	Summary    string
	SessionID  string
	ExitCode   *int
	StartedAt  *int64
	FinishedAt *int64
	Outcome    *AdeRunOutcome
	// Purpose is AdeRunPurposeRebase (outside the workflow), AdeRunPurposeReview, or "" for a step
	// run.
	Purpose string
	// SpecJSON is a rebase run's AdeRebaseSpec or a review round's AdeReviewSpec ("" otherwise).
	SpecJSON string
	Launch   AdeRunLaunch
}

// AdeRunPurposeRebase mirrors ade_runs.purpose's CHECK.
const AdeRunPurposeRebase = "rebase"

// AdeRunPurposeReview marks a review round: an agent run answering a review step's comments.
const AdeRunPurposeReview = "review"

// AdeReviewSpec is a review round's plan, stored in ade_runs.spec_json.
type AdeReviewSpec struct {
	ReviewRunID string   `json:"reviewRunId"`
	Round       int      `json:"round"`
	Route       string   `json:"route"`
	CommentIDs  []string `json:"commentIds"`
	HeadBefore  string   `json:"headBefore,omitempty"`
	// HeadAfter is the worktree tip when the round ended ("" while it runs).
	HeadAfter string `json:"headAfter,omitempty"`
	// GitRepoID and Branch key the comments in review.db.
	GitRepoID string `json:"gitRepoId"`
	Branch    string `json:"branch"`
	Fallback  bool   `json:"fallback,omitempty"`
	// AllowedTools are the target step's tools; launch adds the reply and finish tools.
	AllowedTools []string `json:"allowedTools,omitempty"`
}

// AdeReview is one row of ade_reviews: the review step run's send state.
type AdeReview struct {
	RunID             string
	Route             string
	TargetRunID       string
	DedicatedClaudeID string
	Rounds            int
}

// AdeRunOutcome is a run's stored end state: shared outcome, agent report and git facts.
type AdeRunOutcome struct {
	runoutcome.Outcome
	Report *AgentReport `json:"report,omitempty"`
	Rebase *RebaseFacts `json:"rebase,omitempty"`
	// Route is where the result sent the step: next, end, stop, a step id, `back:<id>` or `retry`.
	Route string `json:"route,omitempty"`
}

// AgentReport is the optional detail of a finish_step call.
type AgentReport struct {
	ConflictedFiles []string `json:"conflictedFiles,omitempty"`
	LastGitError    string   `json:"lastGitError,omitempty"`
	Tried           string   `json:"tried,omitempty"`
}

// RebaseFacts is what git showed after a rebase run ended.
type RebaseFacts struct {
	Verified        bool         `json:"verified"`
	InProgress      bool         `json:"inProgress"`
	Aborted         bool         `json:"aborted"`
	OntoRef         string       `json:"ontoRef"`
	OntoTip         string       `json:"ontoTip"`
	ConflictedFiles []string     `json:"conflictedFiles"`
	Branches        []BranchShas `json:"branches"`
	Pushed          *bool        `json:"pushed"`
}

// BranchShas is one rebased branch's tip before and after, and whether it sits on its base.
type BranchShas struct {
	BranchID string `json:"branchId"`
	Name     string `json:"name"`
	Before   string `json:"before"`
	After    string `json:"after"`
	OnBase   bool   `json:"onBase"`
}

// AdeRebaseSpec is a rebase run's plan, stored in ade_runs.spec_json.
type AdeRebaseSpec struct {
	CodeRepoID    string           `json:"codeRepoId"`
	Repo          string           `json:"repo"`
	Remote        string           `json:"remote"`
	OntoRef       string           `json:"ontoRef"`
	OntoName      string           `json:"ontoName"`
	OntoTipBefore string           `json:"ontoTipBefore"`
	ChangeBase    bool             `json:"changeBase"`
	Stack         []AdeRebaseStack `json:"stack"`
	Push          bool             `json:"push"`
	Autostash     bool             `json:"autostash"`
	// Review is a review branch the rebase must leave alone (Queue after).
	Review string `json:"review,omitempty"`
}

// AdeRebaseStack is one rebase branch, root first: ParentRef is its new parent, ParentBefore the
// parent's old tip.
type AdeRebaseStack struct {
	BranchID     string `json:"branchId"`
	Name         string `json:"name"`
	Worktree     string `json:"worktree"`
	ParentRef    string `json:"parentRef"`
	ParentName   string `json:"parentName"`
	ParentBefore string `json:"parentBefore"`
	Before       string `json:"before"`
}

// AdeRunLaunch is a run's launch spec, non-empty on a never-launched row or a restart-stopped run
// (ResumeID only).
type AdeRunLaunch struct {
	// Note stays on the run while it runs.
	Note string
	// ResumeID, when set, continues that Claude session with Prompt as the message.
	ResumeID string
	Prompt   string
	// Extra is added after a fresh run's composed prompt.
	Extra string
}

// AdeRunState* mirror ade_runs.state's CHECK.
const (
	AdeRunPending = "pending"
	AdeRunRunning = "running"
	AdeRunStuck   = "stuck"
	AdeRunFailed  = "failed"
	AdeRunBack    = "back"
	AdeRunDone    = "done"
	// AdeRunReview is a review step run waiting for the user; it has no process.
	AdeRunReview = "review"
)

// AdeRunPatch holds only what the caller changes; nil = unchanged.
type AdeRunPatch struct {
	State      *string
	Note       *string
	Summary    *string
	SessionID  *string
	ExitCode   *int
	StartedAt  *int64
	FinishedAt *int64
	Outcome    *AdeRunOutcome
	Launch     *AdeRunLaunch
	SpecJSON   *string
}

// AdeWorktreeSetup is one row of ade_worktree_setup.
type AdeWorktreeSetup struct {
	BranchID   string
	State      string
	StartedAt  int64
	FinishedAt *int64
	ExitCode   *int
	// Note is why the setup failed ("" otherwise).
	Note string
}

// AdeRepoEnv is one environment of a repo file.
type AdeRepoEnv struct {
	Name              string
	DeployedShaScript string
	// DeployedShaRun runs a Run-module script instead of DeployedShaScript.
	DeployedShaRun *ScriptRef
}

// Equal reports whether e and o configure the same environment.
func (e AdeRepoEnv) Equal(o AdeRepoEnv) bool {
	return e.Name == o.Name && e.DeployedShaScript == o.DeployedShaScript && e.DeployedShaRun.Equal(o.DeployedShaRun)
}

// AdeRepoConfig is a code repo joined with its import source and repo-file settings; no file means
// defaults.
type AdeRepoConfig struct {
	CodeRepoID          string
	RepoID              string // code_repos.repo_id: the key of its repo file
	Name                string
	Root                string
	Nickname            string
	Source              string
	IntegrationBranches []string
	Environments        []AdeRepoEnv
}

// AdeFolder is one row of ade_folders plus the number of repos imported from it.
type AdeFolder struct {
	Path      string
	Watch     bool
	Hidden    bool
	RepoCount int
	// HiddenCount is how many of the folder's imported repos are hidden.
	HiddenCount int
}

// AdeBranchMark is the last tip seen contained in a target or environment; only RecordMerge sets
// Recorded.
type AdeBranchMark struct {
	BranchID  string
	Kind      string
	Name      string
	MergedTip string
	Recorded  bool
	UpdatedAt int64
}

// AdeEnvState is one environment's last deploy-script result.
type AdeEnvState struct {
	CodeRepoID string
	Env        string
	Sha        string
	PrevSha    string
	Error      string
	CheckedAt  int64
}

// AdeBranchKind* are the ade_task_branches.kind values: mine (local user's), review (someone
// else's), parked (set aside).
const (
	AdeBranchKindMine   = "mine"
	AdeBranchKindReview = "review"
	AdeBranchKindParked = "parked"
)

// ValidAdeBranchKind mirrors ade_task_branches.kind's CHECK constraint.
func ValidAdeBranchKind(v string) bool {
	switch v {
	case AdeBranchKindMine, AdeBranchKindReview, AdeBranchKindParked:
		return true
	default:
		return false
	}
}

// AdeStatusBy* are ade_tasks.status_by's CHECK values.
const (
	AdeStatusByAuto = "auto"
	AdeStatusByUser = "user"
)

// Slots of ade_task_status_defaults: the automatic status changes.
const (
	AdeStatusSlotNew      = "new"
	AdeStatusSlotStep     = "step"
	AdeStatusSlotReview   = "review"
	AdeStatusSlotFinished = "finished"
)

// Limits of the status set.
const (
	AdeStatusMin     = 1
	AdeStatusMax     = 20
	AdeStatusNameMax = 40
	AdeStatusIDMax   = 40
)

var adeStatusIDPattern = regexp.MustCompile(`^[a-z0-9][a-z0-9_-]*$`)

// ValidAdeStatusID reports a well-formed status id.
func ValidAdeStatusID(id string) bool {
	return len(id) <= AdeStatusIDMax && adeStatusIDPattern.MatchString(id)
}

// AdeTaskStatus is one row of ade_task_statuses.
type AdeTaskStatus struct {
	ID       string
	Name     string
	Color    string
	Position int
}

// Validate asserts one status; an empty ID is allowed (a new status gets a slug).
func (s AdeTaskStatus) Validate() error {
	if s.ID != "" && !ValidAdeStatusID(s.ID) {
		return fmt.Errorf("model: ade task status: invalid id %q", s.ID)
	}
	if n := utf8.RuneCountInString(s.Name); n < 1 || n > AdeStatusNameMax {
		return fmt.Errorf("model: ade task status %q: name needs 1-%d characters", s.ID, AdeStatusNameMax)
	}
	if !palette.ValidStatus(s.Color) {
		return fmt.Errorf("model: ade task status %q: invalid color %q", s.ID, s.Color)
	}
	return nil
}

// DefaultAdeTaskStatuses is the seed set shipped with the app.
func DefaultAdeTaskStatuses() []AdeTaskStatus {
	return []AdeTaskStatus{
		{ID: "todo", Name: "To do", Color: "grey", Position: 0},
		{ID: "in-progress", Name: "In progress", Color: "amber", Position: 1},
		{ID: "in-review", Name: "In review", Color: "blue", Position: 2},
		{ID: "done", Name: "Done", Color: "green", Position: 3},
	}
}

// AdeStatusDefaults names the status of each automatic change; empty keeps the current one, New is
// required.
type AdeStatusDefaults struct {
	New      string
	Step     string
	Review   string
	Finished string
}

// DefaultAdeStatusDefaults is the seed of the defaults.
func DefaultAdeStatusDefaults() AdeStatusDefaults {
	return AdeStatusDefaults{New: "todo", Step: "in-progress", Review: "in-review", Finished: "done"}
}

// Validate asserts every named status is in set and New is named.
func (d AdeStatusDefaults) Validate(set []AdeTaskStatus) error {
	in := func(id string) bool {
		return slices.ContainsFunc(set, func(s AdeTaskStatus) bool { return s.ID == id })
	}
	if d.New == "" {
		return fmt.Errorf("model: ade status defaults: new tasks need a status")
	}
	named := [...]struct{ slot, id string }{{AdeStatusSlotNew, d.New}, {AdeStatusSlotStep, d.Step}, {AdeStatusSlotReview, d.Review}, {AdeStatusSlotFinished, d.Finished}}
	for _, n := range named {
		if n.id != "" && !in(n.id) {
			return fmt.Errorf("model: ade status defaults: %s names unknown status %q", n.slot, n.id)
		}
	}
	return nil
}

// AdeBranchMerge is one merged-into-main record: when, and at which branch tip.
type AdeBranchMerge struct {
	At  int64
	Tip string
}

// AdeBranchFactWrites is what a board build or Refresh writes back to branch rows.
type AdeBranchFactWrites struct {
	HadCommits []string                  // latch had_commits = 1
	Recounted  map[string]bool           // branch id -> recounted had_commits, clears recount_commits
	Merged     map[string]AdeBranchMerge // record merged_at + merged_tip
	Unmerged   map[string]string         // branch id -> stale merged_tip to clear
}
