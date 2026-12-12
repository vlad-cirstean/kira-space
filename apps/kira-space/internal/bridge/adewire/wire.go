// Package adewire holds the ADE v2 wire contract: the JSON shapes of AdeTaskService results,
// arguments and push payloads. Every field is always present; nullable is a pointer; slices and
// maps are never nil. Changing a key, type or value set is a contract change.
package adewire

import (
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// MaxTaskNameBytes bounds a task title, typed or taken from a host link.
const MaxTaskNameBytes = 500

// StepKind is 'agent' | 'script' | 'review' | 'manual'.
type StepKind = string

// Step kinds.
const (
	KindAgent  StepKind = "agent"
	KindScript StepKind = "script"
	KindReview StepKind = "review"
	KindManual StepKind = "manual"
)

// TaskStatus is a status id from the user's status set.
type TaskStatus = string

// RunsOn is 'once' | 'each repo' | `only ${string}`.
type RunsOn = string

// RunState is 'pending' | 'running' | 'stuck' | 'failed' | 'back' | 'done' | 'review'.
type RunState = string

// LogKind is 'run' | 'setup'.
type LogKind = string

type Jira struct {
	Key string `json:"key"`
	URL string `json:"url"`
}

// TaskJira is the task's Jira slot: the input plus how the row reads.
type TaskJira struct {
	Key  string   `json:"key"`
	URL  string   `json:"url"`
	Face LinkFace `json:"face"`
}

type DirtyEntry struct {
	Code string `json:"code"`
	Path string `json:"path"`
}

type RemoteOpError struct {
	Kind          string  `json:"kind"`
	Message       string  `json:"message"`
	RemoteMessage *string `json:"remoteMessage"`
}

type Environment struct {
	Name              string `json:"name"`
	DeployedShaScript string `json:"deployedShaScript"`
}

type Repo struct {
	CodeRepoID          string        `json:"codeRepoId"`
	Name                string        `json:"name"`
	Nickname            string        `json:"nickname"`
	Path                string        `json:"path"`
	Source              string        `json:"source"`
	UsedByTasks         bool          `json:"usedByTasks"`
	IntegrationBranches []string      `json:"integrationBranches"`
	PrepareScript       string        `json:"prepareScript"`
	PrepareTimeout      string        `json:"prepareTimeout"`
	WorktreeBasePath    string        `json:"worktreeBasePath"`
	Environments        []Environment `json:"environments"`
	// File is the stem of the applying repo file, "" if none.
	File    string       `json:"file"`
	Problem *RepoProblem `json:"problem"`
}

// RepoProblem is why a repo's file is invalid; the last good values keep applying.
type RepoProblem struct {
	Line    int    `json:"line"`
	Message string `json:"message"`
}

type Folder struct {
	Path        string `json:"path"`
	Watch       bool   `json:"watch"`
	Hidden      bool   `json:"hidden"`
	RepoCount   int    `json:"repoCount"`
	HiddenCount int    `json:"hiddenCount"`
}

type ReposResult struct {
	Repos   []Repo   `json:"repos"`
	Folders []Folder `json:"folders"`
}

type FolderImportResult struct {
	Folder   Folder   `json:"folder"`
	Imported []string `json:"imported"`
}

// StepResult is one result a step may report through finish_step.
type StepResult struct {
	ID          string `json:"id"`
	OK          bool   `json:"ok"`
	Description string `json:"description"`
	Next        string `json:"next"`
	Loop        bool   `json:"loop"`
}

// WorkflowStep is one workflow step; fields of other kinds hold zero values.
type WorkflowStep struct {
	ID      string     `json:"id"`
	Name    string     `json:"name"`
	Kind    StepKind   `json:"kind"`
	Status  TaskStatus `json:"status"` // '' uses the default of the step's kind
	Skip    bool       `json:"skip"`
	Session bool       `json:"session"` // manual: open a Claude Code session
	Command string     `json:"command"` // script
	RunsOn  RunsOn     `json:"runsOn"`  // agent, script, review; '' on an outside-repo step
	// OutsideRepo runs the step once in the task folder, outside every repo.
	OutsideRepo bool         `json:"outsideRepo"`
	Before      string       `json:"before"` // 'auto' | 'approval'
	Results     []StepResult `json:"results"`
	// MaxReturns caps returns to this or an earlier step before the run stops; 0 means none (review
	// steps).
	MaxReturns   int      `json:"maxReturns"`
	Timeout      string   `json:"timeout"`
	Prompt       string   `json:"prompt"` // agent prompt; manual: first session message
	AllowedTools []string `json:"allowedTools"`
	// DbMcp gives the step's agent sessions the Kira Studio tools.
	DbMcp bool `json:"dbMcp"`
	// SmartScript runs the named smart script instead of Prompt; Params map names to values.
	SmartScript string              `json:"smartScript"`
	Params      map[string][]string `json:"params"`
	// Review marks steps that wait for the user instead of running an agent.
	Review *ReviewStepConfig `json:"review"`
	// Sandbox is what the step may do on the machine; always set, default off.
	Sandbox StepSandbox `json:"sandbox"`
	// Settings are stage settings per agent provider id; empty means provider defaults.
	Settings map[string]map[string]string `json:"settings"`
	// Agent is the provider id for the step's new conversations; "" uses the Agent setting.
	Agent string `json:"agent"`
	// Use is the library step id ("" = inline); other fields hold the effective, overridden value.
	Use string `json:"use,omitempty"`
	// PromptExtra is workflow text appended to Prompt; set on a reference only.
	PromptExtra string `json:"promptExtra,omitempty"`
}

// StageSettingSpec is one setting the editor offers, from the provider catalog.
type StageSettingSpec struct {
	Provider      string `json:"provider"`
	ProviderLabel string `json:"providerLabel"`
	Key           string `json:"key"`
	Kind          string `json:"kind"` // "int"
	Min           int    `json:"min"`
	Max           int    `json:"max"`
	Label         string `json:"label"`
	Hint          string `json:"hint"`
}

// Sandbox access levels.
const (
	SandboxWrite = "write"
	SandboxRead  = "read"
	SandboxOff   = "off"
)

// StepSandbox is a step's agent policy; Read and Allow are extra read-only and read-write paths,
// absolute or ~/.
type StepSandbox struct {
	Access  string   `json:"access"`
	Read    []string `json:"read"`
	Allow   []string `json:"allow"`
	Network bool     `json:"network"`
}

// DefaultSandbox is the policy without a sandbox block: unconfined, network on.
func DefaultSandbox() StepSandbox {
	return StepSandbox{Access: SandboxOff, Read: []string{}, Allow: []string{}, Network: true}
}

// WriteSandbox writes the worktree with network on; blocks without access and rebase runs use it.
func WriteSandbox() StepSandbox {
	return StepSandbox{Access: SandboxWrite, Read: []string{}, Allow: []string{}, Network: true}
}

// Normalized fills the default into a zero value.
func (s StepSandbox) Normalized() StepSandbox {
	if s.Access == "" {
		return DefaultSandbox()
	}
	if s.Read == nil {
		s.Read = []string{}
	}
	if s.Allow == nil {
		s.Allow = []string{}
	}
	return s
}

// IsDefault reports whether s equals the default policy.
func (s StepSandbox) IsDefault() bool {
	s = s.Normalized()
	d := DefaultSandbox()
	return s.Access == d.Access && len(s.Read) == 0 && len(s.Allow) == 0 && s.Network == d.Network
}

// Review step routes.
const (
	ReviewSendImplementer = "implementer"
	ReviewSendNew         = "new"
)

// ReviewStepConfig: Implementer names the earlier prompt step whose session takes comments; "" is
// the nearest.
type ReviewStepConfig struct {
	SendTo      string `json:"sendTo"` // ReviewSendImplementer | ReviewSendNew
	Implementer string `json:"implementer"`
}

type Workflow struct {
	ID    string         `json:"id"`
	Name  string         `json:"name"`
	Steps []WorkflowStep `json:"steps"`
}

type WorkflowError struct {
	Line    int    `json:"line"`
	Message string `json:"message"`
}

type WorkflowEntry struct {
	FileName string         `json:"fileName"`
	Path     string         `json:"path"`
	Workflow *Workflow      `json:"workflow"`
	Error    *WorkflowError `json:"error"`
	UsedBy   int            `json:"usedBy"`
	// Hash identifies the file's current text; Save refuses a draft built on another one.
	Hash string `json:"hash"`
}

type WorkflowsResult struct {
	Dir       string          `json:"dir"`
	Workflows []WorkflowEntry `json:"workflows"`
	// Sandbox says whether step sandboxes are enforced on this OS.
	Sandbox SandboxSupport `json:"sandbox"`
	// StageSettings is every stage setting the registered providers take, in catalog order.
	StageSettings []StageSettingSpec `json:"stageSettings"`
	// Steps is the step library; StepsDir is its folder.
	Steps    []StepEntry `json:"steps"`
	StepsDir string      `json:"stepsDir"`
	// Playbooks are the markdown playbooks in the same folder.
	Playbooks []PlaybookEntry `json:"playbooks"`
}

// Playbook is what Kira parses of a markdown playbook: its title and phase titles.
type Playbook struct {
	ID     string   `json:"id"`
	Name   string   `json:"name"`
	Phases []string `json:"phases"`
	// Bodies hold each phase's text for the stop gate; never on the wire.
	Bodies []PhaseBody `json:"-"`
}

// Phase is the body of the phase titled title, ignoring case; false when none has that title.
func (p Playbook) Phase(title string) (PhaseBody, bool) {
	for _, b := range p.Bodies {
		if strings.EqualFold(b.Title, title) {
			return b, true
		}
	}
	return PhaseBody{}, false
}

// PhaseBody is one playbook phase: its first paragraph and its "Done when:" lines.
type PhaseBody struct {
	Title    string
	Intro    string
	DoneWhen []string
}

type PlaybookEntry struct {
	FileName string         `json:"fileName"`
	Path     string         `json:"path"`
	Hash     string         `json:"hash"`
	Playbook *Playbook      `json:"playbook"`
	Error    *WorkflowError `json:"error"`
}

type PlaybookText struct {
	FileName string `json:"fileName"`
	Path     string `json:"path"`
	Text     string `json:"text"`
	// Hash identifies Text; SavePlaybookArgs.BaseHash sends it back.
	Hash string `json:"hash"`
}

type WorkflowYaml struct {
	FileName string `json:"fileName"`
	Path     string `json:"path"`
	Yaml     string `json:"yaml"`
	// Hash identifies Yaml; SaveWorkflowYamlArgs.BaseHash sends it back.
	Hash string `json:"hash"`
}

type WorkflowValidation struct {
	Workflow *Workflow      `json:"workflow"`
	Error    *WorkflowError `json:"error"`
}

type WorktreeSetup struct {
	State      string `json:"state"` // 'running' | 'ready' | 'failed'
	StartedAt  int64  `json:"startedAt"`
	FinishedAt *int64 `json:"finishedAt"`
	ExitCode   *int   `json:"exitCode"`
	Note       string `json:"note"` // why it failed, '' otherwise
}

type Deployment struct {
	Env            string `json:"env"`
	DeployedSha    string `json:"deployedSha"`
	CheckedAt      int64  `json:"checkedAt"`
	Status         string `json:"status"` // 'deployed' | 'stale' | 'not deployed' | 'unknown'
	MissingCommits int    `json:"missingCommits"`
	Note           string `json:"note"`
	Error          string `json:"error"`
}

type Integration struct {
	Target   string `json:"target"`
	Status   string `json:"status"` // 'merged' | 'stale' | 'not merged'
	Note     string `json:"note"`
	Recorded bool   `json:"recorded"`
}

// ChangeRequest is a pull or merge request, named in the host's wording by the repo's Info.
type ChangeRequest struct {
	Number int    `json:"number"`
	Title  string `json:"title"`
	State  string `json:"state"`
	URL    string `json:"url"`
	// BaseRef is the target branch; '' when unknown (an archived snapshot).
	BaseRef string `json:"baseRef"`
	// ChecksState is '' | SUCCESS | FAILURE | PENDING | ERROR | EXPECTED.
	ChecksState string `json:"checksState"`
	// ReviewDecision is '' | APPROVED | CHANGES_REQUESTED | REVIEW_REQUIRED.
	ReviewDecision string `json:"reviewDecision,omitempty"`
	// Mergeable is '' | mergeable | conflicting.
	Mergeable string `json:"mergeable,omitempty"`
	// AutoMerge marks auto-merge on.
	AutoMerge bool `json:"autoMerge,omitempty"`
}

type Branch struct {
	ID                  string         `json:"id"`
	TaskID              string         `json:"taskId"`
	CodeRepoID          string         `json:"codeRepoId"`
	Name                string         `json:"name"`
	Kind                string         `json:"kind"` // 'mine' | 'review' | 'parked'
	Owner               string         `json:"owner"`
	Base                string         `json:"base"`
	BaseBranchID        string         `json:"baseBranchId"`
	BaseOwner           string         `json:"baseOwner"`
	BaseMissing         bool           `json:"baseMissing"`
	BasePendingFrom     string         `json:"basePendingFrom"`
	RebaseInProgress    bool           `json:"rebaseInProgress"`
	Tip                 string         `json:"tip"`
	Ahead               int            `json:"ahead"`
	Behind              int            `json:"behind"`
	Upstream            string         `json:"upstream"`
	UpstreamAhead       int            `json:"upstreamAhead"`
	UpstreamBehind      int            `json:"upstreamBehind"`
	MergedIntoMain      bool           `json:"mergedIntoMain"`
	MergedAt            *int64         `json:"mergedAt"`
	Worktree            string         `json:"worktree"` // branch checkout path; '' if detached or none
	Setup               *WorktreeSetup `json:"setup"`
	Integration         []Integration  `json:"integration"`
	Deployments         []Deployment   `json:"deployments"`
	ConflictsIfRebased  []string       `json:"conflictsIfRebased"`
	ConflictCheck       string         `json:"conflictCheck"`       // 'checking' | 'done' | 'failed'
	ConflictCheckReason string         `json:"conflictCheckReason"` // '' unless failed
	Dirty               []DirtyEntry   `json:"dirty"`
	DirtyToken          string         `json:"dirtyToken"` // fingerprint of Dirty, "" when clean
	LastCommitAt        *int64         `json:"lastCommitAt"`
	AddedAt             int64          `json:"addedAt"`
	Origin              string         `json:"origin"` // '' user | 'agent'
	// Detached: worktree on a detached commit as its branch is checked out elsewhere.
	Detached *BranchDetached `json:"detached,omitempty"`
	// BranchMissing: the row's branch and worktree folder were removed outside Kira Space.
	BranchMissing bool `json:"branchMissing,omitempty"`
	// UnadoptedWorktree: a folder under Kira's worktree dir holds the row's branch but is not the
	// row's own.
	UnadoptedWorktree string `json:"unadoptedWorktree,omitempty"`
	// Shared lists the other live rows of the repo and branch name.
	Shared []BranchPeer `json:"shared,omitempty"`
}

type Pair struct {
	A         string   `json:"a"`
	B         string   `json:"b"`
	Shared    []string `json:"shared"`
	Conflicts []string `json:"conflicts"`
	// Checking is set while the merge-tree check runs; conflicts is empty until then.
	Checking bool `json:"checking,omitempty"`
	// CheckFailed is set when the check failed after retries; conflicts is empty, unknown.
	CheckFailed bool `json:"checkFailed,omitempty"`
}

type Run struct {
	ID         string   `json:"id"`
	TaskID     string   `json:"taskId"`
	StepID     string   `json:"stepId"`
	BranchID   string   `json:"branchId"`
	Attempt    int      `json:"attempt"`
	State      RunState `json:"state"`
	Loops      int      `json:"loops"`
	Note       string   `json:"note"`
	Summary    string   `json:"summary"`
	SessionID  string   `json:"sessionId"`
	ExitCode   *int     `json:"exitCode"`
	StartedAt  *int64   `json:"startedAt"`
	FinishedAt *int64   `json:"finishedAt"`
	Purpose    string   `json:"purpose"` // '' step run | 'rebase'
	// Returns counts how many times this branch's step went back, up to this attempt.
	Returns int `json:"returns"`
	// Resumable says a restart stopped the run mid-session; ResumeRun continues it.
	Resumable bool `json:"resumable"`
	// Review is set on a review step run only.
	Review *RunReview `json:"review"`
	// Sandbox is the badge of a headless run's sandbox; null if none.
	Sandbox *RunSandboxBadge `json:"sandbox"`

	Outcome *model.AdeRunOutcome `json:"outcome"`
}

// RunSandboxBadge summarises a run's sandbox for the run line.
type RunSandboxBadge struct {
	Access   string `json:"access"`
	Enforced bool   `json:"enforced"`
	Denials  int    `json:"denials"`
	// Last is the last kept denial as "op target"; "" when none.
	Last string `json:"last"`
}

// SandboxSupport says whether this OS enforces step sandboxes; Reason explains when not.
type SandboxSupport struct {
	Enforced bool   `json:"enforced"`
	Reason   string `json:"reason"`
}

// SandboxDenial is one operation the sandbox blocked.
type SandboxDenial struct {
	At      int64  `json:"at"`
	Op      string `json:"op"`
	Target  string `json:"target"`
	Process string `json:"process"`
}

// RunSandboxDetail is what the sandbox popover and profile dialog show for a run.
type RunSandboxDetail struct {
	Access   string   `json:"access"`
	Enforced bool     `json:"enforced"`
	Reason   string   `json:"reason"`
	Write    []string `json:"write"`
	Read     []string `json:"read"`
	Allow    []string `json:"allow"`
	Network  bool     `json:"network"`
	Profile  string   `json:"profile"`
	// Denials are the first distinct denials; DenialCount counts every one.
	Denials     []SandboxDenial `json:"denials"`
	DenialCount int             `json:"denialCount"`
}

// Review phases of RunReview.Phase.
const (
	ReviewPhaseWaiting = "waiting"
	ReviewPhaseSent    = "sent"
	ReviewPhaseWorking = "working"
	ReviewPhaseStuck   = "stuck"
	ReviewPhaseDone    = "done"
)

// RunReview is where a review run stands: waiting, a pending, working or stuck round, or finished.
type RunReview struct {
	Phase string `json:"phase"`
	Round int    `json:"round"`
	Route string `json:"route"`
	Note  string `json:"note"`
}

// ReviewCandidate is an agent run that can take the review comments.
type ReviewCandidate struct {
	RunID      string `json:"runId"`
	Step       string `json:"step"`
	Attempt    int    `json:"attempt"`
	FinishedAt *int64 `json:"finishedAt"`
}

// ReviewRound is the latest send of a review run.
type ReviewRound struct {
	Run      Run    `json:"run"`
	N        int    `json:"n"`
	Route    string `json:"route"`
	Fallback bool   `json:"fallback"`
	// Commits counts the commits the round added; nil when unknown or unfinished.
	Commits *int `json:"commits"`
}

// ReviewStepState is a branch's review step; Run nil means none.
type ReviewStepState struct {
	Run                *Run              `json:"run"`
	StepName           string            `json:"stepName"`
	Results            []StepResult      `json:"results"`
	Route              string            `json:"route"`
	TargetRunID        string            `json:"targetRunId"`
	DefaultTargetRunID string            `json:"defaultTargetRunId"`
	Candidates         []ReviewCandidate `json:"candidates"`
	Round              *ReviewRound      `json:"round"`
}

type SendReviewArgs struct {
	RunID       string `json:"runId"`
	Route       string `json:"route"`
	TargetRunID string `json:"targetRunId"`
}

type FinishReviewArgs struct {
	RunID  string `json:"runId"`
	Result string `json:"result"`
	Note   string `json:"note"`
}

// ReviewEvent is the payload of ChannelReview. A comment write names its review session in
// GitRepoID and Branch instead, with TaskID and BranchID empty.
type ReviewEvent struct {
	TaskID    string `json:"taskId"`
	BranchID  string `json:"branchId"`
	GitRepoID string `json:"gitRepoId,omitempty"`
	Branch    string `json:"branch,omitempty"`
}

type Task struct {
	ID      string    `json:"id"`
	Kind    string    `json:"kind"` // 'task' | 'review' | 'parked'
	Title   string    `json:"title"`
	Owner   string    `json:"owner"`
	Jira    *TaskJira `json:"jira"`
	HostURL string    `json:"hostUrl"`
	// HostLink names HostURL when a registered provider recognises it.
	HostLink   *githost.Link `json:"hostLink"`
	WorkflowID string        `json:"workflowId"`
	// EntryStepID is the task's last entered step; 'done' when finished, '' without a workflow.
	EntryStepID string `json:"entryStepId"`
	// Since is the pass watermark, "<stepId>/<branchId>" to attempt; runs at or below are history.
	Since map[string]int `json:"since"`
	// Workflow is the version a started task runs, nil until it starts; WorkflowOutdated: the live
	// file differs.
	Workflow         *Workflow `json:"workflow"`
	WorkflowOutdated bool      `json:"workflowOutdated"`
	Est              string    `json:"est"`
	// Notes is derived: the task's user notes, newest first, joined by a blank line.
	Notes     string   `json:"notes"`
	Color     int      `json:"color"`
	BranchIDs []string `json:"branchIds"`
	Runs      []Run    `json:"runs"`
	CreatedAt int64    `json:"createdAt"`
	// StatusID is the task's status; StatusBy is who set it last: 'auto' or 'user'.
	StatusID string `json:"statusId"`
	StatusBy string `json:"statusBy"`
	// StatusStep is the workflow step whose position set the status; empty before start.
	StatusStep string `json:"statusStep"`
	// HandoverIn is the newest handed handover, nil before any; HandoverDrafts are open drafts,
	// never nil.
	HandoverIn     *Handover  `json:"handoverIn"`
	HandoverDrafts []Handover `json:"handoverDrafts"`
	// ParentID is the spawning orchestrator; ParentTitle and ParentArchived describe it, even if
	// archived.
	ParentID       string `json:"parentId,omitempty"`
	ParentTitle    string `json:"parentTitle,omitempty"`
	ParentArchived bool   `json:"parentArchived,omitempty"`
	// HostID is the Docker host the task runs in; empty is Local.
	HostID string `json:"hostId,omitempty"`
	// NeedsYou is derived: the latest message to the user has no later orchestrator or user event.
	NeedsYou bool `json:"needsYou,omitempty"`
	// Orchestrator is derived: whether an orchestrator can take a Kira request now.
	Orchestrator OrchestratorInfo `json:"orchestrator"`
}

// Orchestrator states: live idles and takes a request at once, busy takes it at its turn end, down
// ran once and has no running session, none never ran.
const (
	OrchestratorLive = "live"
	OrchestratorBusy = "busy"
	OrchestratorDown = "down"
	OrchestratorNone = "none"
)

// OrchestratorInfo is the orchestrator's state; Waiting counts Kira requests it has not received.
type OrchestratorInfo struct {
	State   string `json:"state"`
	Waiting int    `json:"waiting"`
	// Restarts counts Kira's restarts of a crashed orchestrator since its last clean turn.
	Restarts int `json:"restarts"`
}

// BranchHolder names where a branch is checked out: 'task' (TaskID, BranchID), 'main', 'other' or
// 'none'.
type BranchHolder struct {
	Kind     string `json:"kind"`
	TaskID   string `json:"taskId"`
	BranchID string `json:"branchId"`
	Worktree string `json:"worktree"`
}

// BranchDetached marks a row on a detached commit as its branch is checked out elsewhere.
type BranchDetached struct {
	Worktree string       `json:"worktree"`
	Holder   BranchHolder `json:"holder"`
	// Head is the branch checked out in Worktree; "" is detached or none.
	Head string `json:"head"`
}

// BranchPeer is another live row of the same repo and branch name.
type BranchPeer struct {
	TaskID   string `json:"taskId"`
	BranchID string `json:"branchId"`
	Attached bool   `json:"attached"`
}

// Handover is text a stage leaves the next; a 'draft' stays open until the task moves.
type Handover struct {
	ID           string `json:"id"`
	TaskID       string `json:"taskId"`
	FromStepID   string `json:"fromStepId"`
	FromStepName string `json:"fromStepName"`
	ToStepID     string `json:"toStepId"`
	ToStepName   string `json:"toStepName"`
	Body         string `json:"body"`
	Source       string `json:"source"`
	State        string `json:"state"`
	Finished     bool   `json:"finished"`
	Dismissed    bool   `json:"dismissed"`
	Edited       bool   `json:"edited"`
	SessionID    string `json:"sessionId"` // the Kira session that wrote it; '' = user or unknown
	CreatedAt    int64  `json:"createdAt"`
	UpdatedAt    int64  `json:"updatedAt"`
	// FromTaskID and FromTaskTitle name the child ('child' source) or parent ('orchestrator'
	// brief).
	FromTaskID    string `json:"fromTaskId,omitempty"`
	FromTaskTitle string `json:"fromTaskTitle,omitempty"`
	// TargetBranchID and TargetLabel ("repo · branch") name the run branch of an open draft when
	// the step runs on several.
	TargetBranchID string `json:"targetBranchId,omitempty"`
	TargetLabel    string `json:"targetLabel,omitempty"`
}

type HandoversResult struct {
	Handovers []Handover `json:"handovers"`
}

// Timeline event kinds, actor roles and step marks (the timeline contract).
const (
	EventStepsSet     = "steps.set"
	EventStepEnter    = "step.enter"
	EventStepGoto     = "step.goto"
	EventStepFinish   = "step.finish"
	EventWorkflowPick = "workflow.pick"
	EventStatusSet    = "status.set"
	EventMessage      = "message"
	EventDivergence   = "divergence"
	EventSpawn        = "spawn"
	EventRestart      = "restart"

	DecisionAccept     = "accept"
	DecisionSendBack   = "sendBack"
	DecisionSkip       = "skip"
	DecisionDivergence = "divergence"

	MarkCurrent = "current"
	MarkDone    = "done"
	MarkPartial = "partial"
	MarkFailed  = "failed"
	MarkSkipped = "skipped"
	MarkAdded   = "added"
	MarkPending = "pending"
)

// StepListEntry is one entry of a step list, at the top or one level down as a substep; OnFail is
// text, never resolved. State is empty or pending|partial|done|skipped; a nil Steps leaves the
// entry's substeps as they are.
type StepListEntry struct {
	Name   string           `json:"name"`
	Goal   string           `json:"goal,omitempty"`
	OnFail string           `json:"onFail,omitempty"`
	State  string           `json:"state,omitempty"`
	Reason string           `json:"reason,omitempty"`
	Steps  *[]StepListEntry `json:"steps,omitempty"`
}

// TimelineActor says who wrote an event: role is orchestrator, step, user or kira.
type TimelineActor struct {
	Role      string `json:"role"`
	SessionID string `json:"sessionId,omitempty"`
	Name      string `json:"name,omitempty"`
}

// TimelineEvent is one append-only record of a task; the fields a kind does not use are empty.
// OffRoute is derived: the event left the declared route.
type TimelineEvent struct {
	ID          string          `json:"id"`
	TaskID      string          `json:"taskId"`
	At          int64           `json:"at"`
	Kind        string          `json:"kind"`
	Actor       TimelineActor   `json:"actor"`
	Steps       []StepListEntry `json:"steps,omitempty"`
	Step        string          `json:"step,omitempty"`
	From        string          `json:"from,omitempty"`
	To          string          `json:"to,omitempty"`
	Outcome     string          `json:"outcome,omitempty"`
	Reason      string          `json:"reason,omitempty"`
	Workflow    string          `json:"workflow,omitempty"`
	Status      string          `json:"status,omitempty"`
	Text        string          `json:"text,omitempty"`
	DeliveredAt int64           `json:"deliveredAt,omitempty"`
	OffRoute    bool            `json:"offRoute,omitempty"`
	// Decision is the orchestrator's answer to a finished step: accept, sendBack, skip or
	// divergence. FinishOf is the finish event id a decision or a forwarded message answers.
	Decision string `json:"decision,omitempty"`
	FinishOf string `json:"finishOf,omitempty"`
	// Spawn is what a spawn event started.
	Spawn *Spawned `json:"spawn,omitempty"`
	// Request is the kind of a Kira request message: rebase, queue or changeBase; Branch names the
	// branch it concerns.
	Request  string `json:"request,omitempty"`
	BranchID string `json:"branchId,omitempty"`
	Branch   string `json:"branch,omitempty"`
	// Attempt numbers a restart event; Count is the comments a review request carried.
	Attempt int `json:"attempt,omitempty"`
	Count   int `json:"count,omitempty"`
}

// Spawned is an agent the orchestrator started: Model and Effort are what it asked for, "" for the
// provider default.
type Spawned struct {
	Name     string `json:"name"`
	Provider string `json:"provider"`
	Model    string `json:"model,omitempty"`
	Effort   string `json:"effort,omitempty"`
	Worktree string `json:"worktree"`
}

// TimelineStep is one step of the rail, or one of its substeps; Mark is the
// current|done|partial|failed|skipped|added|pending enum and Repeats counts entries into the step.
// Closed counts the substeps that are done or skipped.
type TimelineStep struct {
	Name    string         `json:"name"`
	Goal    string         `json:"goal,omitempty"`
	OnFail  string         `json:"onFail,omitempty"`
	Reason  string         `json:"reason,omitempty"`
	Mark    string         `json:"mark"`
	Repeats int            `json:"repeats"`
	Closed  int            `json:"closed"`
	Steps   []TimelineStep `json:"steps,omitempty"`
	// OffPlaybook is derived: the task picked a playbook and no phase of it bears this name.
	// Divergence is the reason an accepted divergence gave, "" for none.
	OffPlaybook bool   `json:"offPlaybook,omitempty"`
	Divergence  string `json:"divergence,omitempty"`
}

// TaskTimeline is a task's timeline: the newest events (oldest first), the derived rail, its
// canonical text, the current step, the status shown and the needs-you flag.
type TaskTimeline struct {
	Events    []TimelineEvent `json:"events"`
	Steps     []TimelineStep  `json:"steps"`
	StepsText string          `json:"stepsText"`
	Closed    int             `json:"closed"`
	Total     int             `json:"total"`
	Current   string          `json:"current"`
	StatusID  string          `json:"statusId"`
	NeedsYou  bool            `json:"needsYou"`
	// Playbook is the latest workflow.pick value; PlaybookFound says it names a playbook file
	// (off-playbook marks need it).
	Playbook      string `json:"playbook"`
	PlaybookFound bool   `json:"playbookFound"`
}

// AddNoteArgs appends a user note to a task's chain.
type AddNoteArgs struct {
	TaskID string `json:"taskId"`
	Body   string `json:"body"`
}

// TaskProofStep is one step of an attached proof session, without its data.
type TaskProofStep struct {
	Ordinal     int    `json:"ordinal"`
	ID          string `json:"id"`
	Description string `json:"description"`
	View        string `json:"view"`
	Source      string `json:"source"`
}

// TaskProof is a task's proof folder proofs/<Slug>/ and cache; ProofID names the session.
type TaskProof struct {
	ProofID   string          `json:"proofId"`
	Name      string          `json:"name"`
	Summary   string          `json:"summary"`
	ClosedAt  int64           `json:"closedAt"`
	LinkedAt  int64           `json:"linkedAt"`
	Slug      string          `json:"slug"`
	SessionID string          `json:"sessionId"`
	Rev       int             `json:"rev"`
	Pending   bool            `json:"pending"`
	Steps     []TaskProofStep `json:"steps"`
}

type TaskProofsResult struct {
	Proofs []TaskProof `json:"proofs"`
}

// DbAuditLimit is a limit an exemption request lifts, with its threshold.
type DbAuditLimit struct {
	Name      string `json:"name"`
	Threshold string `json:"threshold"`
}

// DbAuditApproval is an approval raised in a Kira Studio call; Outcome: pending, approved, denied,
// timedOut, abandoned, queueFull, tooLarge or heldFull.
type DbAuditApproval struct {
	ID              string         `json:"id"`
	Subject         string         `json:"subject"`
	Reason          string         `json:"reason"`
	Stage           string         `json:"stage"`
	Outcome         string         `json:"outcome"`
	RaisedAt        int64          `json:"raisedAt"`
	ResolvedAt      *int64         `json:"resolvedAt"`
	ExemptionLimits []DbAuditLimit `json:"exemptionLimits"`
	ExemptionReason string         `json:"exemptionReason"`
}

// DbAuditEntry is an agent tool call on the Kira Studio session server; Statement is masked (no
// literals); Status: running, ok, error, refused or cancelled.
type DbAuditEntry struct {
	ID                 string            `json:"id"`
	SessionID          string            `json:"sessionId"`
	StepID             string            `json:"stepId"`
	StepName           string            `json:"stepName"`
	Tool               string            `json:"tool"`
	ConnectionName     string            `json:"connectionName"`
	Mode               string            `json:"mode"`
	Target             string            `json:"target"`
	Statement          string            `json:"statement"`
	StatementLen       int               `json:"statementLen"`
	StatementWithheld  bool              `json:"statementWithheld"`
	StatementTruncated bool              `json:"statementTruncated"`
	Summary            string            `json:"summary"`
	Status             string            `json:"status"`
	Error              string            `json:"error"`
	StartedAt          int64             `json:"startedAt"`
	DurationMs         *int64            `json:"durationMs"`
	Approvals          []DbAuditApproval `json:"approvals"`
}

// DbAuditArgs asks for a task's newest Limit calls; 0 means the default page.
type DbAuditArgs struct {
	TaskID string `json:"taskId"`
	Limit  int    `json:"limit"`
}

// DbAuditResult lists the newest calls; Total counts every call the task holds, so a list shorter
// than Total has older calls to load.
type DbAuditResult struct {
	Entries []DbAuditEntry `json:"entries"`
	Total   int            `json:"total"`
}

// DbAuditEvent is the payload of ChannelDbAudit: the task whose trail changed.
type DbAuditEvent struct {
	TaskID string `json:"taskId"`
}

type UpdateHandoverArgs struct {
	ID string `json:"id"`
	// Body '' deletes the row.
	Body string `json:"body"`
	// UpdatedAt is the row's updatedAt when the edit began; a newer row refuses the write. 0 skips
	// the check.
	UpdatedAt int64 `json:"updatedAt"`
}

// StepDoneArgs ends the current manual step; non-empty Notes replace the stage's draft handover,
// empty drops it.
type StepDoneArgs struct {
	TaskID string  `json:"taskId"`
	Notes  *string `json:"notes,omitempty"`
	// CloseSessions closes the stage sessions of the move first.
	CloseSessions bool `json:"closeSessions,omitempty"`
}

// TaskStatusDef is one status of the user's set; Color is one of 16 status colours.
type TaskStatusDef struct {
	ID    string `json:"id"`
	Name  string `json:"name"`
	Color string `json:"color"`
}

// StatusDefaults names the status of each automatic change; empty keeps the current one.
type StatusDefaults struct {
	New      string `json:"new"`
	Step     string `json:"step"`
	Review   string `json:"review"`
	Finished string `json:"finished"`
}

type Plan struct {
	Day         map[string]string `json:"day"`
	Order       []string          `json:"order"`
	QueuedAfter map[string]string `json:"queuedAfter"`
	Unpushed    map[string]bool   `json:"unpushed"`
	// Backlog holds the Backlog shelf's task ids in order.
	Backlog []string `json:"backlog"`
	// Rev names the plan order; SetPlan refuses a write built on another rev.
	Rev string `json:"orderRev"`
}

type HistoryEntry struct {
	TaskID string `json:"taskId"`
	// ParentID is the orchestrator that spawned the archived task.
	ParentID string `json:"parentId,omitempty"`
	Title    string `json:"title"`
	// JiraKey lets the archived finder match a task by its issue key.
	JiraKey     string   `json:"jiraKey,omitempty"`
	CodeRepoIDs []string `json:"codeRepoIds"`
	MergedAt    *int64   `json:"mergedAt"`
	ArchivedAt  int64    `json:"archivedAt"`
}

// ArchivedTask is a read-only archived task with its branch rows; links come from Details
// artifacts.
type ArchivedTask struct {
	Task       Task             `json:"task"`
	ArchivedAt int64            `json:"archivedAt"`
	Branches   []ArchivedBranch `json:"branches"`
}

// ArchivedBranch is one archived branch row; Removed marks a row detached before archive.
type ArchivedBranch struct {
	ID         string `json:"id"`
	CodeRepoID string `json:"codeRepoId"`
	Name       string `json:"name"`
	AddedAt    int64  `json:"addedAt"`
	Removed    bool   `json:"removed"`
}

type RepoState struct {
	CodeRepoID  string `json:"codeRepoId"`
	MainName    string `json:"mainName"`
	Remote      string `json:"remote"`
	LastFetchAt *int64 `json:"lastFetchAt"`
	// Updating is set while git facts recompute past the board deadline; shown facts are the last
	// good.
	Updating bool `json:"updating,omitempty"`
}

type Board struct {
	Tasks            []Task          `json:"tasks"`
	Statuses         []TaskStatusDef `json:"statuses"`
	StatusDefaults   StatusDefaults  `json:"statusDefaults"`
	Branches         []Branch        `json:"branches"`
	Plan             Plan            `json:"plan"`
	Pairs            []Pair          `json:"pairs"`
	Repos            []RepoState     `json:"repos"`
	WorktreeBasePath string          `json:"worktreeBasePath"`
	AutofetchMinutes int             `json:"autofetchMinutes"`
}

type RepoHost struct {
	CodeRepoID string `json:"codeRepoId"`
	Kind       string `json:"kind"` // 'ok' | 'disabled' | 'unavailable'
	// Host is nil when no registered provider matches the repo's remote.
	Host *githost.Info `json:"host"`
}

type ChangeRequestsResult struct {
	Repos    []RepoHost               `json:"repos"`
	Branches map[string]ChangeRequest `json:"branches"`
	// BranchURLs maps branch id to web page, for repos with a host.
	BranchURLs map[string]string `json:"branchUrls"`
}

type CandidateBranch struct {
	CodeRepoID   string `json:"codeRepoId"`
	Name         string `json:"name"`
	Author       string `json:"author"`
	LastCommitAt int64  `json:"lastCommitAt"`
	RemoteOnly   bool   `json:"remoteOnly"`
	Mine         bool   `json:"mine"`
	// Upstream is the tracked remote branch (`origin/feat-x`), "" for none.
	Upstream string `json:"upstream"`
	// Current marks the branch checked out in the repo's main worktree.
	Current bool `json:"current"`
	// Subject is the tip commit's first line.
	Subject string `json:"subject"`
	// Worktree marks a branch checked out in some worktree.
	Worktree bool `json:"worktree"`
}

// CandidateBranchesArgs scopes the listing to one repo; empty = every repo.
type CandidateBranchesArgs struct {
	CodeRepoID string `json:"codeRepoId"`
}

type CandidateBranchesResult struct {
	Branches []CandidateBranch `json:"branches"`
}

type AddExistingBranchResult struct {
	Task   Task   `json:"task"`
	Branch Branch `json:"branch"`
}

type MergedInto struct {
	BranchID string `json:"branchId"`
	Target   string `json:"target"`
}

type RepoRefresh struct {
	CodeRepoID  string         `json:"codeRepoId"`
	RefsChanged int            `json:"refsChanged"`
	MergedInto  []MergedInto   `json:"mergedInto"`
	Error       *RemoteOpError `json:"error"`
}

type RefreshResult struct {
	Repos []RepoRefresh `json:"repos"`
}

type ForcePushResult struct {
	BranchID string         `json:"branchId"`
	Error    *RemoteOpError `json:"error"`
}

type BranchRisk struct {
	BranchID string       `json:"branchId"`
	Worktree string       `json:"worktree"`
	Dirty    []DirtyEntry `json:"dirty"`
	Unmerged int          `json:"unmerged"`
	Blocked  string       `json:"blocked"`
	// DirtyToken fingerprints Dirty (see gitsession.DirtyToken); "" when nothing is uncommitted.
	DirtyToken string `json:"dirtyToken"`
}

type ArchiveRisk struct {
	TaskID   string       `json:"taskId"`
	Branches []BranchRisk `json:"branches"`
}

// Required service states.
const (
	ServiceRunning    = "running"
	ServiceStopped    = "stopped"
	ServiceNoWorktree = "noWorktree"
	ServiceInvalid    = "invalid"
)

// RequiredService is a repo service a task needs, and whether a Kira run is live.
type RequiredService struct {
	CodeRepoID string              `json:"codeRepoId"`
	BranchID   string              `json:"branchId"` // "" for a service in its own folder
	Script     string              `json:"script"`   // the name the repo file gives
	ScriptID   string              `json:"scriptId"` // "" when State is invalid
	Params     map[string][]string `json:"params"`
	State      string              `json:"state"` // running | stopped | noWorktree | invalid
	RunID      string              `json:"runId"`
	Problem    string              `json:"problem"`
}

// RequiredServices is what a task needs running before work starts.
type RequiredServices struct {
	Items []RequiredService `json:"items"`
}

type StartRunResult struct {
	RunIDs []string `json:"runIds"`
}

type LogChunk struct {
	Seq    int    `json:"seq"`
	At     int64  `json:"at"`
	Stream string `json:"stream"` // 'stdout' | 'stderr' | 'event'
	Text   string `json:"text"`
}

type LogPage struct {
	Kind      LogKind    `json:"kind"`
	ID        string     `json:"id"`
	Chunks    []LogChunk `json:"chunks"`
	NextSeq   int        `json:"nextSeq"`
	Done      bool       `json:"done"`
	Truncated bool       `json:"truncated"`
}

type Session struct {
	ID             string `json:"id"`
	AgentSessionID string `json:"agentSessionId"`
	Provider       string `json:"provider"`
	Mode           string `json:"mode"`     // 'tui' | 'headless'
	State          string `json:"state"`    // 'running' | 'stopped'
	Activity       string `json:"activity"` // '' | 'input' | 'working' | 'waiting' | 'idle'
	TerminalID     string `json:"terminalId"`
	TaskID         string `json:"taskId"`
	BranchID       string `json:"branchId"`
	StepID         string `json:"stepId"`
	RunID          string `json:"runId"`
	Resumes        string `json:"resumes"`
	Purpose        string `json:"purpose"` // '' | 'review'
	Cwd            string `json:"cwd"`
	StartedAt      int64  `json:"startedAt"`
	LastActiveAt   int64  `json:"lastActiveAt"`
	// Background is a running TUI session's live background task count.
	Background int `json:"background"`
	// Unseen: the session finished and the user has not viewed it since.
	Unseen bool `json:"unseen"`
	// Sandbox is the badge of a manual step session's sandbox; null if none.
	Sandbox *RunSandboxBadge `json:"sandbox"`
}

type SessionsResult struct {
	Sessions []Session `json:"sessions"`
}

type Launch struct {
	TerminalID string `json:"terminalId"`
	SessionID  string `json:"sessionId"`
	Command    string `json:"command"`
	Cwd        string `json:"cwd"`
}

// BoardChangedEvent is ChannelBoard's payload; empty TaskIDs means any task may have changed.
type BoardChangedEvent struct {
	Refs    bool     `json:"refs"`    // git refs, branch facts or change requests may have changed
	TaskIDs []string `json:"taskIds"` // changed tasks; null means unknown, treat as all
	History bool     `json:"history"` // archived tasks may have changed: refetch History
}

// HistoryResult is the archived tasks, newest first; read apart from the board so a board push
// does not carry them.
type HistoryResult struct {
	History []HistoryEntry `json:"history"`
}

type RunsChangedEvent struct {
	Runs []Run `json:"runs"`
}

type LogEvent struct {
	Kind   LogKind    `json:"kind"`
	ID     string     `json:"id"`
	Chunks []LogChunk `json:"chunks"`
}

type OpenSessionEvent struct {
	TaskID    string `json:"taskId"`
	BranchID  string `json:"branchId"`
	SessionID string `json:"sessionId"`
}

type CreateTaskArgs struct {
	Title string `json:"title"`
	Jira  *Jira  `json:"jira"`
	// LinkText is a pasted tracker link or Jira key: a code host issue or change request link in
	// any common form, or a Jira key or issue link; the backend reads it and, with no Title,
	// titles the task from it.
	LinkText    string   `json:"linkText,omitempty"`
	HostURL     string   `json:"hostUrl"`
	Notes       string   `json:"notes"` // first note; '' adds none
	CodeRepoIDs []string `json:"codeRepoIds"`
	WorkflowID  string   `json:"workflowId"`
	// Bases maps a code repo id to its branch base; a missing repo starts from main.
	Bases map[string]BaseChoice `json:"bases"`
	// Day is the plan day (YYYY-MM-DD); nil lands in Later.
	Day *string `json:"day"`
	// HostID runs the task in that Docker host; empty is Local. Fixed for the task's life.
	HostID string `json:"hostId,omitempty"`
}

type TaskPatch struct {
	Title     *string `json:"title"`
	Jira      *Jira   `json:"jira"`
	ClearJira bool    `json:"clearJira"`
	HostURL   *string `json:"hostUrl"`
	Est       *string `json:"est"`
	Color     *int    `json:"color"`
	Kind      *string `json:"kind"` // 'task' | 'parked'
	// StatusID moves the task to that status by hand.
	StatusID *string `json:"statusId"`
}

// SaveStatusesArgs rewrites the status set in order and the defaults; a status with an empty ID is
// new.
type SaveStatusesArgs struct {
	Statuses []TaskStatusDef   `json:"statuses"`
	Defaults StatusDefaults    `json:"defaults"`
	Reassign map[string]string `json:"reassign"`
}

type SaveStatusesResult struct {
	Statuses []TaskStatusDef `json:"statuses"`
	Defaults StatusDefaults  `json:"defaults"`
}

type UpdateTaskArgs struct {
	TaskID string    `json:"taskId"`
	Patch  TaskPatch `json:"patch"`
}

type AddTaskRepoArgs struct {
	TaskID     string      `json:"taskId"`
	CodeRepoID string      `json:"codeRepoId"`
	Base       *BaseChoice `json:"base"`
}

// SetTaskBranchArgs names a task row's branch: an existing git branch or a new name.
type SetTaskBranchArgs struct {
	BranchID string `json:"branchId"`
	Name     string `json:"name"`
	Existing bool   `json:"existing"`
	// DiscardToken is the Branch.DirtyToken the user saw: it confirms deleting exactly that
	// uncommitted set; "" discards nothing.
	DiscardToken string `json:"discardToken"`
}

// RemoveTaskRowArgs detaches a task row; DiscardToken works as in SetTaskBranchArgs.
type RemoveTaskRowArgs struct {
	BranchID     string `json:"branchId"`
	DiscardToken string `json:"discardToken"`
}

// ArchiveTaskArgs: DiscardTokens maps branch id to the confirmed DirtyToken; a dirty worktree
// without one refuses.
type ArchiveTaskArgs struct {
	TaskID        string            `json:"taskId"`
	DiscardTokens map[string]string `json:"discardTokens"`
}

// UpdateTaskRepoArgs swaps the repo of a row whose branch is not created.
type UpdateTaskRepoArgs struct {
	BranchID   string `json:"branchId"`
	CodeRepoID string `json:"codeRepoId"`
}

type AddExistingBranchArgs struct {
	CodeRepoID string `json:"codeRepoId"`
	Name       string `json:"name"`
	TaskID     string `json:"taskId"`
}

type HostLinkArgs struct {
	URL    string `json:"url"`
	TaskID string `json:"taskId"` // '' = new task; ResolveHostLink ignores it
}

// LinkTextArgs is text a search field holds.
type LinkTextArgs struct {
	Text string `json:"text"`
}

// LinkReading is what pasted text is: kind "changeRequest", "issue", "jira" or "branch" (a tree
// link), "" for anything else.
type LinkReading struct {
	Kind  string `json:"kind"`
	Label string `json:"label"`
}

// HostLinkTarget is the branch a pasted link names, before anything is fetched.
type HostLinkTarget struct {
	CodeRepoID    string         `json:"codeRepoId"`
	Remote        string         `json:"remote"`
	Branch        string         `json:"branch"`    // local name AddHostLink attaches
	HeadOwner     string         `json:"headOwner"` // '' unless Fork
	Fork          bool           `json:"fork"`
	Author        string         `json:"author"` // change request author login; '' for a branch link
	ChangeRequest *ChangeRequest `json:"changeRequest"`
	OnTaskID      string         `json:"onTaskId"` // live task already holding Branch
}

type SetPlanArgs struct {
	Rev   string             `json:"orderRev"` // Plan.Rev the order was built from
	Order []string           `json:"order"`
	Days  map[string]*string `json:"days"`
}

type SetQueuedAfterArgs struct {
	BranchID      string `json:"branchId"`
	AfterBranchID string `json:"afterBranchId"`
}

type RefreshArgs struct {
	CodeRepoIDs []string `json:"codeRepoIds"`
}

type BranchArgs struct {
	BranchID string `json:"branchId"`
}

// StartAdHocArgs opens an agent session on a branch; Provider "" uses the Agent setting.
type StartAdHocArgs struct {
	BranchID string `json:"branchId"`
	Provider string `json:"provider"`
}

// Shelf names are the targets of ShelveTask.
const (
	ShelfLater   = "later"
	ShelfBacklog = "backlog"
)

// ShelveTaskArgs moves a task onto a shelf before BeforeID ("" = end).
type ShelveTaskArgs struct {
	TaskID   string `json:"taskId"`
	Shelf    string `json:"shelf"`
	BeforeID string `json:"beforeId"`
}

// CaptureTaskArgs adds a task at the top of Later, or of Day. A Title that is itself one tracker
// link is read as Link.
type CaptureTaskArgs struct {
	Title string `json:"title"`
	// Link is a pasted tracker link or Jira key the task is created linked to; an empty Title, or
	// one equal to Link, takes the link's own title.
	Link string `json:"link,omitempty"`
	// Day is the plan day (YYYY-MM-DD) it lands on, at its top; nil is the top of Later.
	Day *string `json:"day"`
}

type FileNameArgs struct {
	FileName string `json:"fileName"`
}

type SaveWorkflowArgs struct {
	FileName string   `json:"fileName"`
	Workflow Workflow `json:"workflow"`
	// BaseHash is the WorkflowEntry.Hash the draft was built on; "" skips the check.
	BaseHash string `json:"baseHash"`
}

type SaveWorkflowYamlArgs struct {
	FileName string `json:"fileName"`
	Yaml     string `json:"yaml"`
	// BaseHash is the WorkflowYaml.Hash the text was edited from; "" skips the check.
	BaseHash string `json:"baseHash"`
}

type ValidateWorkflowYamlArgs struct {
	Yaml string `json:"yaml"`
}

type SavePlaybookArgs struct {
	FileName string `json:"fileName"`
	Text     string `json:"text"`
	// BaseHash is the PlaybookText.Hash the text was edited from; "" skips the check.
	BaseHash string `json:"baseHash"`
}

// ImportPlaybookArgs names a .md playbook or a workflow .yaml file, which is converted.
type ImportPlaybookArgs struct {
	Path string `json:"path"`
}

type NewPlaybookArgs struct {
	Name string `json:"name"`
}

type FolderArgs struct {
	Path  string `json:"path"`
	Watch bool   `json:"watch"`
}

type FolderHiddenArgs struct {
	Path   string `json:"path"`
	Hidden bool   `json:"hidden"`
}

type PathArgs struct {
	Path string `json:"path"`
}

type RecordMergeArgs struct {
	BranchID string `json:"branchId"`
	Target   string `json:"target"`
}

// BeginMergeArgs grants the branch's task the git steps of merging it into Target; Push adds
// the push of Target.
type BeginMergeArgs struct {
	BranchID string `json:"branchId"`
	Target   string `json:"target"`
	Push     bool   `json:"push"`
}

// StartRunArgs.BranchNames: branchId -> name; "" = derived from the task title.
type StartRunArgs struct {
	TaskID      string            `json:"taskId"`
	BranchNames map[string]string `json:"branchNames"`
	Message     string            `json:"message"`
	// FromStepID, when set, is the caller's seen step; ErrStale if the task moved on.
	FromStepID string `json:"fromStepId,omitempty"`
}

type StepArgs struct {
	TaskID string `json:"taskId"`
	StepID string `json:"stepId"`
}

type RunArgs struct {
	RunID string `json:"runId"`
}

type TaskArgs struct {
	TaskID string `json:"taskId"`
}

type WindowKeyArgs struct {
	WindowKey string `json:"windowKey"`
}

// TaskFilesWindowTarget is the task a Files window shows.
type TaskFilesWindowTarget struct {
	TaskID string `json:"taskId"`
}

// ReviewWindowTarget is what a review window reviews.
type ReviewWindowTarget struct {
	TaskID     string `json:"taskId"`
	BranchID   string `json:"branchId"`
	CodeRepoID string `json:"codeRepoId"`
	GitRepoID  string `json:"gitRepoId"`
	Branch     string `json:"branch"`
	Base       string `json:"base"`
	Worktree   string `json:"worktree"`
	// ChangeRequest is the change request number when the link names it; 0 finds it by branch.
	ChangeRequest int `json:"changeRequest"`
}

// ReviewWorking diffs a branch's worktree against HEAD; Worktree "" has no Files, Head "" is
// unborn.
type ReviewWorking struct {
	Worktree string                                 `json:"worktree"`
	Head     string                                 `json:"head"`
	Files    []porcelain.FileChange                 `json:"files"`
	Reviews  map[string]gitsession.ReviewFileStatus `json:"reviews"`
	Promoted []string                               `json:"promoted"`
	// ContentHashes is each listed file's worktree content hash; echo it on a list mark.
	ContentHashes map[string]string `json:"contentHashes"`
}

// ReviewWorkingFileReview is one uncommitted file's diff with the lines already marked reviewed.
type ReviewWorkingFileReview struct {
	Path           string                 `json:"path"`
	Body           porcelain.FileDiffBody `json:"body"`
	ReviewedRanges []gitreview.LineRange  `json:"reviewedRanges"`
	LineCount      int                    `json:"lineCount"`
	ContentKind    string                 `json:"contentKind"`
}

// ReviewWorkingMarkArgs marks or unmarks uncommitted files; Ranges (one path, worktree lines) null
// marks whole files.
type ReviewWorkingMarkArgs struct {
	BranchID string                `json:"branchId"`
	Paths    []string              `json:"paths"`
	Reviewed bool                  `json:"reviewed"`
	Ranges   []gitreview.LineRange `json:"ranges"`
	// ContentHashes maps path to the caller's seen hash; a changed path is E_CONFLICT, nothing
	// marked; no entry skips the check.
	ContentHashes map[string]string `json:"contentHashes,omitempty"`
}

// ReviewWorkingMarkFile is the status of one path after a mark.
type ReviewWorkingMarkFile struct {
	Path   string                      `json:"path"`
	Review gitsession.ReviewFileStatus `json:"review"`
}

// ReviewWorkingMarkResult lists the marked paths in request order.
type ReviewWorkingMarkResult struct {
	Files []ReviewWorkingMarkFile `json:"files"`
}

// ReviewWorkingCommentsResult is every uncommitted-origin comment of the branch, anchored to the
// current worktree.
type ReviewWorkingCommentsResult struct {
	Comments []gitsession.CommentEntry `json:"comments"`
}

// ReviewWorkingCommentAddArgs adds a comment on uncommitted text.
type ReviewWorkingCommentAddArgs struct {
	BranchID string              `json:"branchId"`
	Path     string              `json:"path"`
	Range    gitreview.LineRange `json:"range"`
	Body     string              `json:"body"`
	Kind     string              `json:"kind"`
	// ContentHash, when set, is the ReviewWorkingDiff hash the caller saw; E_CONFLICT if the file
	// changed.
	ContentHash string `json:"contentHash,omitempty"`
}

// ReviewWorkingDiffArgs names one uncommitted file of a branch's worktree.
type ReviewWorkingDiffArgs struct {
	BranchID string `json:"branchId"`
	Path     string `json:"path"`
}

// ReviewWorkingStampArgs names the worktree files whose stat stamp is wanted.
type ReviewWorkingStampArgs struct {
	BranchID string   `json:"branchId"`
	Paths    []string `json:"paths"`
}

// ReviewWorkingStamp digests size, mtime and mode of the listed files; "" when the branch has no
// worktree.
type ReviewWorkingStamp struct {
	Stamp string `json:"stamp"`
}

// RefSync is one ref of a review against its remote twin; Counts are local refs as of last fetch.
type RefSync struct {
	Name   string `json:"name"`   // spelling the review uses: feat/x or origin/feat/x
	Short  string `json:"short"`  // branch name without remote
	Local  bool   `json:"local"`  // Name is a local branch
	Twin   string `json:"twin"`   // twin spelling, "" when none
	Ahead  int    `json:"ahead"`  // commits Name has over the twin
	Behind int    `json:"behind"` // commits the twin has over Name
	// State is current | behind | ahead | diverged | remote | noRemote.
	State    string `json:"state"`
	Worktree string `json:"worktree"` // where Name is checked out, "" when nowhere
}

// ReviewSync is how fresh a review's branch and base are against their remotes.
type ReviewSync struct {
	Remote      string  `json:"remote"` // default remote, "" when none
	LastFetchAt *int64  `json:"lastFetchAt"`
	Branch      RefSync `json:"branch"`
	Base        RefSync `json:"base"`
}

// ReviewUpdateLocalArgs fast-forwards a review's local branch or base to its remote twin.
type ReviewUpdateLocalArgs struct {
	BranchID string `json:"branchId"`
	Side     string `json:"side"` // branch | base
}

// ReviewFetchResult carries a failed fetch's error; nil on success.
type ReviewFetchResult struct {
	Error *RemoteOpError `json:"error"`
}

// ReviewAgentState is the task's review agent row; HostWindowKey is ” unless it runs.
type ReviewAgentState struct {
	Session       *Session `json:"session"`
	HostWindowKey string   `json:"hostWindowKey"`
}

// ReviewAgentLaunch carries Note when a fresh conversation replaced a resume.
type ReviewAgentLaunch struct {
	Launch  Launch `json:"launch"`
	Resumed bool   `json:"resumed"`
	Note    string `json:"note"`
}

// ForwardReviewArgs sends a branch's open review comments to the orchestrator; Approve also
// approves the branch, with or without comments.
type ForwardReviewArgs struct {
	BranchID string `json:"branchId"`
	Approve  bool   `json:"approve"`
}

// ForwardReviewResult counts the open review comments sent to the orchestrator.
type ForwardReviewResult struct {
	Count int `json:"count"`
}

// PanelForwardItem is one pending panel edit: note, handover, link or field.
type PanelForwardItem struct {
	Key   string `json:"key"`
	Kind  string `json:"kind"`
	Label string `json:"label"`
	At    int64  `json:"at"`
}

// ForwardTarget is a running agent session that takes forwarded panel edits.
type ForwardTarget struct {
	SessionID string `json:"sessionId"`
	Badge     string `json:"badge"`
}

// PanelForward offers to send pending panel edits to the agents running in the task's step.
type PanelForward struct {
	StepID      string             `json:"stepId"`
	StepName    string             `json:"stepName"`
	Items       []PanelForwardItem `json:"items"`
	Targets     []ForwardTarget    `json:"targets"`
	Unreachable int                `json:"unreachable"`
	Dropped     int                `json:"dropped"`
	Preview     string             `json:"preview"`
}

// PanelForwardFailure is a session a forward did not reach.
type PanelForwardFailure struct {
	SessionID string `json:"sessionId"`
	Error     string `json:"error"`
}

// PanelForwardResult says which sessions took the forward, which had ended and which failed.
type PanelForwardResult struct {
	Sent   []string              `json:"sent"`
	Ended  []string              `json:"ended"`
	Failed []PanelForwardFailure `json:"failed"`
}

// ReviewForwardText is the message ForwardReviewComments would send, composed for copying.
type ReviewForwardText struct {
	Text string `json:"text"`
}

type ReadLogArgs struct {
	Kind     LogKind `json:"kind"`
	ID       string  `json:"id"`
	AfterSeq int     `json:"afterSeq"`
}

type TakeOverArgs struct {
	SessionID     string `json:"sessionId"`
	StopIfRunning bool   `json:"stopIfRunning"`
}

type RestartSessionArgs struct {
	SessionID string `json:"sessionId"`
}

type CloseSessionArgs struct {
	SessionID string `json:"sessionId"`
}

type MarkSessionSeenArgs struct {
	SessionID string `json:"sessionId"`
}

type SessionSandboxArgs struct {
	SessionID string `json:"sessionId"`
}

type LaunchStepArgs struct {
	TaskID  string `json:"taskId"`
	Message string `json:"message"`
	// FromStepID, when set, is the caller's seen step; ErrStale if the task moved on.
	FromStepID string `json:"fromStepId,omitempty"`
}

type StartBranchArgs struct {
	BranchID string `json:"branchId"`
	Message  string `json:"message"`
}

type SetTaskWorkflowArgs struct {
	TaskID     string `json:"taskId"`
	WorkflowID string `json:"workflowId"`
	// Confirmed accepts deleting up to ConfirmedRuns runs and ConfirmedLogs logs, the refused
	// counts; more is E_CONFLICT with current counts.
	Confirmed     bool `json:"confirmed,omitempty"`
	ConfirmedRuns int  `json:"confirmedRuns,omitempty"`
	ConfirmedLogs int  `json:"confirmedLogs,omitempty"`
}

type SetTaskStepArgs struct {
	TaskID string `json:"taskId"`
	StepID string `json:"stepId"`
	// FromStepID, when set, is the caller's seen step; ErrStale if the task moved on.
	FromStepID string `json:"fromStepId,omitempty"`
	// Notes, when set, replace the stage's draft handover; empty drops it, nil keeps it.
	Notes *string `json:"notes,omitempty"`
	// CloseSessions closes the stage sessions of the move first.
	CloseSessions bool `json:"closeSessions,omitempty"`
}

// NextPassArgs starts a finished orchestrator task's next pass at its first step; FromStepID, when
// set, is the caller's seen step.
type NextPassArgs struct {
	TaskID        string  `json:"taskId"`
	FromStepID    string  `json:"fromStepId,omitempty"`
	Notes         *string `json:"notes,omitempty"`
	CloseSessions bool    `json:"closeSessions,omitempty"`
}

// NextPassResult names the entered step; Started is false when it is manual or its run did not
// start.
type NextPassResult struct {
	StepID  string `json:"stepId"`
	Started bool   `json:"started"`
}

type SendArgs struct {
	SessionID string `json:"sessionId"`
	Message   string `json:"message"`
}

type FocusSessionArgs struct {
	SessionID string `json:"sessionId"`
	TaskID    string `json:"taskId"`
}

// BaseChoice is a planner branch (BranchID), a git ref (Ref) or, with both empty, the main.
type BaseChoice struct {
	Ref      string `json:"ref"`
	BranchID string `json:"branchId"`
}

type SetBranchBaseArgs struct {
	BranchID string     `json:"branchId"`
	Base     BaseChoice `json:"base"`
}

// OntoArgs rebases BranchID and its stacked branches onto Onto (nil = current base) or QueueWith,
// which becomes their queue parent.
type OntoArgs struct {
	BranchID  string      `json:"branchId"`
	Onto      *BaseChoice `json:"onto"`
	QueueWith string      `json:"queueWith"`
	Push      bool        `json:"push"`
	Autostash bool        `json:"autostash"`
}

// RebaseArgs starts the rebase; Message ” = the default prompt.
type RebaseArgs struct {
	BranchID  string      `json:"branchId"`
	Onto      *BaseChoice `json:"onto"`
	QueueWith string      `json:"queueWith"`
	Push      bool        `json:"push"`
	Autostash bool        `json:"autostash"`
	Message   string      `json:"message"`
}

type RebaseStackItem struct {
	BranchID string `json:"branchId"`
	Name     string `json:"name"`
	Worktree string `json:"worktree"`
	OntoRef  string `json:"ontoRef"`
}

// RebaseBlocker kinds: dirty, running, inProgress, baseMissing, parentDraft, noWorktree,
// attachedElsewhere, setup.
type RebaseBlocker struct {
	BranchID string `json:"branchId"`
	Kind     string `json:"kind"`
	Text     string `json:"text"`
}

type RebasePreview struct {
	Prompt   string            `json:"prompt"`
	Stack    []RebaseStackItem `json:"stack"`
	Blockers []RebaseBlocker   `json:"blockers"`
	NoOp     bool              `json:"noOp"`
}

// Kira request kinds.
const (
	RequestRebase     = "rebase"
	RequestQueue      = "queue"
	RequestChangeBase = "changeBase"
	RequestReview     = "review"
	RequestApprove    = "approve"
)

// AskArgs asks the orchestrator to run a git operation. Onto, QueueWith, Push, Autostash and
// Message are the rebase fields; Message "" = the default prompt.
type AskArgs struct {
	BranchID  string      `json:"branchId"`
	Request   string      `json:"request"`
	Onto      *BaseChoice `json:"onto"`
	QueueWith string      `json:"queueWith"`
	Push      bool        `json:"push"`
	Autostash bool        `json:"autostash"`
	Message   string      `json:"message"`
}

// AskResult: Delivered says the orchestrator took the request now, NoOp that nothing needed doing.
type AskResult struct {
	Delivered bool `json:"delivered"`
	NoOp      bool `json:"noOp"`
}

type RebaseStart struct {
	RunID string `json:"runId"`
	NoOp  bool   `json:"noOp"`
}

type RepoBranchesArgs struct {
	CodeRepoID string `json:"codeRepoId"`
	BranchID   string `json:"branchId"`
}

// BasePick is a base the picker offers; Excluded says why it is not choosable: "" (choosable),
// "self" or "stacked".
type BasePick struct {
	Name      string `json:"name"`
	Local     bool   `json:"local"`
	Remote    bool   `json:"remote"`
	BranchID  string `json:"branchId"`
	TaskID    string `json:"taskId"`
	TaskTitle string `json:"taskTitle"`
	Draft     bool   `json:"draft"`
	Excluded  string `json:"excluded"`
}

type RepoBranches struct {
	MainName string     `json:"mainName"`
	Previous string     `json:"previous"`
	Branches []BasePick `json:"branches"`
}

// Artifact is a task's output or link; detected ones (ID "") are derived on read, stored ones carry
// the row id.
type Artifact struct {
	ID     string `json:"id"`
	Kind   string `json:"kind"` // changeRequest | issue | branch | deployment | doc | link
	Title  string `json:"title"`
	URL    string `json:"url"` // '' none
	Ref    string `json:"ref"` // display ref: #12, PROJ-7, worktree path, short sha, file path
	Status string `json:"status"`
	Repo   string `json:"repo"`   // repo nickname, '' none
	Source string `json:"source"` // task, host, git, agent, user, notes, tracker
	// SessionID is the Kira session that reported it; '' = user, detected or unknown.
	SessionID string `json:"sessionId"`
	CreatedAt int64  `json:"createdAt"`
	// FoundIn lists where a found link (Source 'notes') appears, newest first.
	FoundIn []ArtifactFound `json:"foundIn,omitempty"`
	// Category is the Details section: changeRequest, issue, branch, deployment, docs, chat,
	// design, other.
	Category string `json:"category"`
	// Face is how the row reads (host line, primary text).
	Face LinkFace `json:"face"`
}

// LinkFace is how a link row reads, a primary and a host line, so the frontend parses no URL.
type LinkFace struct {
	Host      string `json:"host"`      // line 2 left; '' none
	HostKind  string `json:"hostKind"`  // web | code | repo | jira | ''
	Primary   string `json:"primary"`   // line 1
	Mono      bool   `json:"mono"`      // Primary is an identifier (key, ref, branch, path): data font
	Secondary string `json:"secondary"` // line 2 right (ref, short sha); '' none
}

// ArtifactFound is a note or handover holding a found link; State is note, draft or handed.
type ArtifactFound struct {
	HandoverID string `json:"handoverId"`
	State      string `json:"state"`
	FromStep   string `json:"fromStep"`
	ToStep     string `json:"toStep"`
	FromTask   string `json:"fromTask"`
	CreatedAt  int64  `json:"createdAt"`
}

// ArtifactGap names a source that failed or timed out; the list is partial.
type ArtifactGap struct {
	Source string `json:"source"` // host | git
	Repo   string `json:"repo"`   // '' when not repo-bound
}

type ArtifactsResult struct {
	Artifacts []Artifact    `json:"artifacts"`
	Gaps      []ArtifactGap `json:"gaps"`
}

// AddLinkArgs is one line of free text the user adds to a task's links.
type AddLinkArgs struct {
	TaskID string `json:"taskId"`
	Text   string `json:"text"`
}

// EditLinkArgs sets exactly one of Text (re-file) or Kind (recategorise, stored rows only).
type EditLinkArgs struct {
	TaskID string `json:"taskId"`
	Slot   string `json:"slot"` // "jira" | "host" | "stored"
	ID     string `json:"id"`
	Text   string `json:"text"`
	Kind   string `json:"kind"`
}

// LinkResult says where a link landed: "jira" or "host" (task slot), "stored" (Artifact is the row)
// or "known" (nothing written).
type LinkResult struct {
	Filed    string    `json:"filed"`
	Kind     string    `json:"kind"`
	Artifact *Artifact `json:"artifact"`
}

type RemoveArtifactArgs struct {
	TaskID string `json:"taskId"`
	ID     string `json:"id"`
}

// DismissFoundLinkArgs hides one found link; URL is any form of it.
type DismissFoundLinkArgs struct {
	TaskID string `json:"taskId"`
	URL    string `json:"url"`
}

// TrackedUpdate is a tracked item with unseen changes; Concepts are unfiltered, the renderer
// applies tracking settings.
type TrackedUpdate struct {
	TaskID    string         `json:"taskId"`
	ItemKey   string         `json:"itemKey"`
	Kind      string         `json:"kind"` // changeRequest | branch
	BranchID  string         `json:"branchId"`
	Label     string         `json:"label"` // "#12", a branch name
	Concepts  []string       `json:"concepts"`
	Counts    map[string]int `json:"counts"` // commentAdded -> new comments
	ChangedAt int64          `json:"changedAt"`
	// ObservedAt is when the snapshot shown was taken; MarkTrackedSeen sends it back.
	ObservedAt int64 `json:"observedAt"`
}

type TrackedUpdatesResult struct {
	Updates []TrackedUpdate `json:"updates"`
}

type MarkTrackedSeenArgs struct {
	TaskID   string   `json:"taskId"`
	ItemKeys []string `json:"itemKeys"` // empty = every item of the task
	// ObservedAt is the newest TrackedUpdate.ObservedAt shown; later changes stay unseen.
	ObservedAt int64 `json:"observedAt"`
}
