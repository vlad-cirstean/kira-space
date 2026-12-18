package model

import (
	"fmt"
)

// AdeTaskKind* are ade_tasks.kind's CHECK values; AdeBranchKind* (below) are the branch kinds.
const (
	AdeTaskKindTask   = "task"
	AdeTaskKindReview = "review"
	AdeTaskKindParked = "parked"
)

// ValidAdeTaskKind mirrors ade_tasks.kind's CHECK.
func ValidAdeTaskKind(v string) bool {
	return v == AdeTaskKindTask || v == AdeTaskKindReview || v == AdeTaskKindParked
}

// IsWorkKind reports a kind that carries work: task (not review or parked).
func IsWorkKind(kind string) bool { return kind == AdeTaskKindTask }

// AdeSetupState* mirror ade_worktree_setup.state's.
const (
	AdeSetupRunning = "running"
	AdeSetupReady   = "ready"
	AdeSetupFailed  = "failed"
)

// AdeTask is one ade_tasks row.
type AdeTask struct {
	ID         string
	Kind       string
	Title      string
	Owner      string
	JiraKey    string
	JiraURL    string
	HostURL    string
	Est        string
	Color      int // slot 0-9
	CreatedAt  int64
	ArchivedAt *int64
	// DoneAt is when the task was marked done (orchestrator finish or by hand); nil while open.
	DoneAt *int64
	// ParentID is the spawning orchestrator; "" otherwise.
	ParentID string
	// HostID is the Docker host the task runs in; "" is Local. Set at creation, never changed.
	HostID string
	// SandboxAccess is the owner's sandbox choice for every agent of the task: off, read or write.
	SandboxAccess string
	// SandboxHarden adds the hardening extras to a sandboxed session.
	SandboxHarden bool
	// SandboxNetwork is the owner's network choice: on, off or allowlist; SandboxHosts is the
	// allowlist.
	SandboxNetwork string
	SandboxHosts   []string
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
	// SandboxAccess and SandboxHarden set the owner's sandbox choice.
	SandboxAccess  *string
	SandboxHarden  *bool
	SandboxNetwork *string
	SandboxHosts   *[]string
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
	// BaseInferred marks a Base Kira worked out from git on adoption; an explicit set clears it.
	BaseInferred bool
	QueuedAfter  string
	Position     int
	HadCommits   bool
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

// AdeRebaseSpec is a rebase's plan.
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
