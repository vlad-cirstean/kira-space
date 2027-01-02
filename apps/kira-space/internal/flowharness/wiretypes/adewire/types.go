// Package adewire is the test copy of the wire types of apps/kira-space/internal/bridge/adewire.
package adewire

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/porcelain"
)

type DetailsFolder struct {
	Path string `json:"path"`
}

type Jira struct {
	Key string `json:"key"`
	URL string `json:"url"`
}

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
	File                string        `json:"file"`
	Problem             *RepoProblem  `json:"problem"`
}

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

type LaunchSandbox struct {
	Access  string   `json:"access"`
	Harden  bool     `json:"harden"`
	Network string   `json:"network"`
	Hosts   []string `json:"hosts"`
}

type SandboxCoverage struct {
	Access  string `json:"access"`
	Network string `json:"network"`
	Harden  string `json:"harden"`
}

type SandboxDenial struct {
	SessionID string `json:"sessionId"`
	Op        string `json:"op"`
	Target    string `json:"target"`
	At        int64  `json:"at"`
}

type WorkflowError struct {
	Line    int    `json:"line"`
	Message string `json:"message"`
}

type WorkflowsResult struct {
	Dir       string          `json:"dir"`
	Playbooks []PlaybookEntry `json:"playbooks"`
}

type Playbook struct {
	ID     string   `json:"id"`
	Name   string   `json:"name"`
	Phases []string `json:"phases"`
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
	Hash     string `json:"hash"`
}

type WorktreeSetup struct {
	State      string `json:"state"`
	StartedAt  int64  `json:"startedAt"`
	FinishedAt *int64 `json:"finishedAt"`
	ExitCode   *int   `json:"exitCode"`
	Note       string `json:"note"`
}

type Deployment struct {
	Env            string `json:"env"`
	DeployedSha    string `json:"deployedSha"`
	CheckedAt      int64  `json:"checkedAt"`
	Status         string `json:"status"`
	MissingCommits int    `json:"missingCommits"`
	Note           string `json:"note"`
	Error          string `json:"error"`
}

type Integration struct {
	Target   string `json:"target"`
	Status   string `json:"status"`
	Note     string `json:"note"`
	Recorded bool   `json:"recorded"`
}

type ChangeRequest struct {
	Number         int    `json:"number"`
	Title          string `json:"title"`
	State          string `json:"state"`
	URL            string `json:"url"`
	BaseRef        string `json:"baseRef"`
	ChecksState    string `json:"checksState"`
	ReviewDecision string `json:"reviewDecision,omitempty"`
	Mergeable      string `json:"mergeable,omitempty"`
	AutoMerge      bool   `json:"autoMerge,omitempty"`
	Comments       *int   `json:"comments,omitempty"`
	Reviews        *int   `json:"reviews,omitempty"`
}

type BranchChanges struct {
	Files   int `json:"files"`
	Added   int `json:"added"`
	Deleted int `json:"deleted"`
}

type Branch struct {
	ID                  string          `json:"id"`
	TaskID              string          `json:"taskId"`
	CodeRepoID          string          `json:"codeRepoId"`
	Name                string          `json:"name"`
	Kind                string          `json:"kind"`
	Owner               string          `json:"owner"`
	Base                string          `json:"base"`
	BaseBranchID        string          `json:"baseBranchId"`
	BaseOwner           string          `json:"baseOwner"`
	BaseMissing         bool            `json:"baseMissing"`
	BasePendingFrom     string          `json:"basePendingFrom"`
	BaseInferred        bool            `json:"baseInferred,omitempty"`
	RemoteTip           string          `json:"remoteTip,omitempty"`
	RebaseInProgress    bool            `json:"rebaseInProgress"`
	Tip                 string          `json:"tip"`
	Ahead               int             `json:"ahead"`
	Behind              int             `json:"behind"`
	Upstream            string          `json:"upstream"`
	UpstreamAhead       int             `json:"upstreamAhead"`
	UpstreamBehind      int             `json:"upstreamBehind"`
	MergedIntoMain      bool            `json:"mergedIntoMain"`
	MergedAt            *int64          `json:"mergedAt"`
	Worktree            string          `json:"worktree"`
	Setup               *WorktreeSetup  `json:"setup"`
	Integration         []Integration   `json:"integration"`
	Deployments         []Deployment    `json:"deployments"`
	ConflictsIfRebased  []string        `json:"conflictsIfRebased"`
	ConflictCheck       string          `json:"conflictCheck"`
	ConflictCheckReason string          `json:"conflictCheckReason"`
	Dirty               []DirtyEntry    `json:"dirty"`
	DirtyToken          string          `json:"dirtyToken"`
	LastCommitAt        *int64          `json:"lastCommitAt"`
	DiffStat            *BranchChanges  `json:"diffStat,omitempty"`
	AddedAt             int64           `json:"addedAt"`
	Origin              string          `json:"origin"`
	Temp                bool            `json:"temp,omitempty"`
	Detached            *BranchDetached `json:"detached,omitempty"`
	BranchMissing       bool            `json:"branchMissing,omitempty"`
	UnadoptedWorktree   string          `json:"unadoptedWorktree,omitempty"`
	Shared              []BranchPeer    `json:"shared,omitempty"`
	WorktreeOp          string          `json:"worktreeOp,omitempty"`
	WorktreeError       string          `json:"worktreeError,omitempty"`
}

type Pair struct {
	A           string   `json:"a"`
	B           string   `json:"b"`
	Shared      []string `json:"shared"`
	Conflicts   []string `json:"conflicts"`
	Checking    bool     `json:"checking,omitempty"`
	CheckFailed bool     `json:"checkFailed,omitempty"`
}

type ReviewEvent struct {
	TaskID    string `json:"taskId"`
	BranchID  string `json:"branchId"`
	GitRepoID string `json:"gitRepoId,omitempty"`
	Branch    string `json:"branch,omitempty"`
}

type Task struct {
	ID             string           `json:"id"`
	Kind           string           `json:"kind"`
	Title          string           `json:"title"`
	Owner          string           `json:"owner"`
	Jira           *TaskJira        `json:"jira"`
	HostURL        string           `json:"hostUrl"`
	HostLink       *githost.Link    `json:"hostLink"`
	Est            string           `json:"est"`
	Notes          string           `json:"notes"`
	Color          int              `json:"color"`
	BranchIDs      []string         `json:"branchIds"`
	CreatedAt      int64            `json:"createdAt"`
	Step           string           `json:"step"`
	Status         string           `json:"status"`
	Done           bool             `json:"done"`
	HandoverDrafts []Handover       `json:"handoverDrafts"`
	ParentID       string           `json:"parentId,omitempty"`
	ParentTitle    string           `json:"parentTitle,omitempty"`
	ParentArchived bool             `json:"parentArchived,omitempty"`
	HostID         string           `json:"hostId,omitempty"`
	Sandbox        LaunchSandbox    `json:"sandbox"`
	SandboxDenial  *SandboxDenial   `json:"sandboxDenial"`
	Orchestrator   OrchestratorInfo `json:"orchestrator"`
}

type OrchestratorInfo struct {
	State string `json:"state"`
}

type BranchHolder struct {
	Kind     string `json:"kind"`
	TaskID   string `json:"taskId"`
	BranchID string `json:"branchId"`
	Worktree string `json:"worktree"`
}

type BranchDetached struct {
	Worktree string       `json:"worktree"`
	Holder   BranchHolder `json:"holder"`
	Head     string       `json:"head"`
}

type BranchPeer struct {
	TaskID   string `json:"taskId"`
	BranchID string `json:"branchId"`
	Attached bool   `json:"attached"`
}

type Handover struct {
	ID            string `json:"id"`
	TaskID        string `json:"taskId"`
	FromStepID    string `json:"fromStepId"`
	FromStepName  string `json:"fromStepName"`
	ToStepID      string `json:"toStepId"`
	ToStepName    string `json:"toStepName"`
	Body          string `json:"body"`
	Source        string `json:"source"`
	State         string `json:"state"`
	Finished      bool   `json:"finished"`
	Dismissed     bool   `json:"dismissed"`
	Edited        bool   `json:"edited"`
	SessionID     string `json:"sessionId"`
	CreatedAt     int64  `json:"createdAt"`
	UpdatedAt     int64  `json:"updatedAt"`
	FromTaskID    string `json:"fromTaskId,omitempty"`
	FromTaskTitle string `json:"fromTaskTitle,omitempty"`
}

type HandoversResult struct {
	Handovers []Handover `json:"handovers"`
}

type StepListEntry struct {
	Name   string           `json:"name"`
	Goal   string           `json:"goal,omitempty"`
	OnFail string           `json:"onFail,omitempty"`
	State  string           `json:"state,omitempty"`
	Reason string           `json:"reason,omitempty"`
	Steps  *[]StepListEntry `json:"steps,omitempty"`
}

type TimelineActor struct {
	Role      string `json:"role"`
	SessionID string `json:"sessionId,omitempty"`
	Name      string `json:"name,omitempty"`
}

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
	SentAt      int64           `json:"sentAt,omitempty"`
	MailState   string          `json:"mailState,omitempty"`
	FromTitle   string          `json:"fromTitle,omitempty"`
	OffRoute    bool            `json:"offRoute,omitempty"`
	Decision    string          `json:"decision,omitempty"`
	FinishOf    string          `json:"finishOf,omitempty"`
	Spawn       *Spawned        `json:"spawn,omitempty"`
	Request     string          `json:"request,omitempty"`
	BranchID    string          `json:"branchId,omitempty"`
	Branch      string          `json:"branch,omitempty"`
	Attempt     int             `json:"attempt,omitempty"`
	Count       int             `json:"count,omitempty"`
	Reminder    string          `json:"reminder,omitempty"`
	Agent       string          `json:"agent,omitempty"`
	Tool        string          `json:"tool,omitempty"`
	Resumed     bool            `json:"resumed,omitempty"`
	Ended       string          `json:"ended,omitempty"`
	Code        int             `json:"code,omitempty"`
	Number      int             `json:"number,omitempty"`
	Cause       string          `json:"cause,omitempty"`
	ChildID     string          `json:"childId,omitempty"`
	Title       string          `json:"title,omitempty"`
	Op          string          `json:"op,omitempty"`
	Target      string          `json:"target,omitempty"`
	Sandbox     *LaunchSandbox  `json:"sandbox,omitempty"`
}

type Spawned struct {
	Name     string `json:"name"`
	Provider string `json:"provider"`
	Model    string `json:"model,omitempty"`
	Effort   string `json:"effort,omitempty"`
	Worktree string `json:"worktree"`
}

type TimelineStep struct {
	Name        string         `json:"name"`
	Goal        string         `json:"goal,omitempty"`
	OnFail      string         `json:"onFail,omitempty"`
	Reason      string         `json:"reason,omitempty"`
	Mark        string         `json:"mark"`
	Repeats     int            `json:"repeats"`
	Closed      int            `json:"closed"`
	Steps       []TimelineStep `json:"steps,omitempty"`
	OffPlaybook bool           `json:"offPlaybook,omitempty"`
	Divergence  string         `json:"divergence,omitempty"`
}

type TaskTimeline struct {
	Events        []TimelineEvent `json:"events"`
	Steps         []TimelineStep  `json:"steps"`
	StepsText     string          `json:"stepsText"`
	Closed        int             `json:"closed"`
	Total         int             `json:"total"`
	Current       string          `json:"current"`
	Status        string          `json:"status"`
	Playbook      string          `json:"playbook"`
	PlaybookFound bool            `json:"playbookFound"`
}

type AddNoteArgs struct {
	TaskID string `json:"taskId"`
	Body   string `json:"body"`
}

type TaskProofStep struct {
	Ordinal     int    `json:"ordinal"`
	ID          string `json:"id"`
	Description string `json:"description"`
	View        string `json:"view"`
	Source      string `json:"source"`
}

type TaskProof struct {
	ProofID   string          `json:"proofId"`
	Name      string          `json:"name"`
	Summary   string          `json:"summary"`
	ClosedAt  int64           `json:"closedAt"`
	LinkedAt  int64           `json:"linkedAt"`
	Slug      string          `json:"slug"`
	SessionID string          `json:"sessionId"`
	Rev       int             `json:"rev"`
	Steps     []TaskProofStep `json:"steps"`
}

type TaskProofsResult struct {
	Proofs []TaskProof `json:"proofs"`
}

type DbAuditLimit struct {
	Name      string `json:"name"`
	Threshold string `json:"threshold"`
}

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

type DbAuditArgs struct {
	TaskID string `json:"taskId"`
	Limit  int    `json:"limit"`
}

type DbAuditResult struct {
	Entries []DbAuditEntry `json:"entries"`
	Total   int            `json:"total"`
}

type DbAuditEvent struct {
	TaskID string `json:"taskId"`
}

type UpdateHandoverArgs struct {
	ID        string `json:"id"`
	Body      string `json:"body"`
	UpdatedAt int64  `json:"updatedAt"`
}

type Plan struct {
	Day         map[string]string `json:"day"`
	Order       []string          `json:"order"`
	QueuedAfter map[string]string `json:"queuedAfter"`
	Unpushed    map[string]bool   `json:"unpushed"`
	Backlog     []string          `json:"backlog"`
	Rev         string            `json:"orderRev"`
}

type HistoryEntry struct {
	TaskID      string   `json:"taskId"`
	ParentID    string   `json:"parentId,omitempty"`
	Title       string   `json:"title"`
	JiraKey     string   `json:"jiraKey,omitempty"`
	CodeRepoIDs []string `json:"codeRepoIds"`
	MergedAt    *int64   `json:"mergedAt"`
	ArchivedAt  int64    `json:"archivedAt"`
}

type ArchivedTask struct {
	Task       Task             `json:"task"`
	ArchivedAt int64            `json:"archivedAt"`
	Branches   []ArchivedBranch `json:"branches"`
}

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
	Updating    bool   `json:"updating,omitempty"`
}

type Board struct {
	Tasks            []Task               `json:"tasks"`
	Branches         []Branch             `json:"branches"`
	Plan             Plan                 `json:"plan"`
	Pairs            []Pair               `json:"pairs"`
	Repos            []RepoState          `json:"repos"`
	WorktreeBasePath string               `json:"worktreeBasePath"`
	AutofetchMinutes int                  `json:"autofetchMinutes"`
	SandboxCoverage  SandboxCoverage      `json:"sandboxCoverage"`
	Unattached       []UnattachedWorktree `json:"unattached,omitempty"`
}

type UnattachedWorktree struct {
	CodeRepoID string   `json:"codeRepoId"`
	Path       string   `json:"path"`
	Branch     string   `json:"branch"`
	Candidates []string `json:"candidates"`
	SeenAt     int64    `json:"seenAt"`
}

type AttachWorktreeArgs struct {
	TaskID     string `json:"taskId"`
	CodeRepoID string `json:"codeRepoId"`
	Path       string `json:"path"`
}

type RepoHost struct {
	CodeRepoID string        `json:"codeRepoId"`
	Kind       string        `json:"kind"`
	Host       *githost.Info `json:"host"`
}

type ChangeRequestsResult struct {
	Repos      []RepoHost               `json:"repos"`
	Branches   map[string]ChangeRequest `json:"branches"`
	BranchURLs map[string]string        `json:"branchUrls"`
}

type CandidateBranch struct {
	CodeRepoID   string `json:"codeRepoId"`
	Name         string `json:"name"`
	Author       string `json:"author"`
	LastCommitAt int64  `json:"lastCommitAt"`
	RemoteOnly   bool   `json:"remoteOnly"`
	Mine         bool   `json:"mine"`
	Upstream     string `json:"upstream"`
	Current      bool   `json:"current"`
	Subject      string `json:"subject"`
	Worktree     bool   `json:"worktree"`
}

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
	BranchID   string       `json:"branchId"`
	Worktree   string       `json:"worktree"`
	Dirty      []DirtyEntry `json:"dirty"`
	Unmerged   int          `json:"unmerged"`
	Blocked    string       `json:"blocked"`
	DirtyToken string       `json:"dirtyToken"`
}

type ArchiveRisk struct {
	TaskID   string       `json:"taskId"`
	Branches []BranchRisk `json:"branches"`
}

type RequiredService struct {
	CodeRepoID string              `json:"codeRepoId"`
	BranchID   string              `json:"branchId"`
	Script     string              `json:"script"`
	ScriptID   string              `json:"scriptId"`
	Params     map[string][]string `json:"params"`
	State      string              `json:"state"`
	RunID      string              `json:"runId"`
	Problem    string              `json:"problem"`
}

type RequiredServices struct {
	Items []RequiredService `json:"items"`
}

type LogChunk struct {
	Seq    int    `json:"seq"`
	At     int64  `json:"at"`
	Stream string `json:"stream"`
	Text   string `json:"text"`
}

type LogPage struct {
	Kind      string     `json:"kind"`
	ID        string     `json:"id"`
	Chunks    []LogChunk `json:"chunks"`
	NextSeq   int        `json:"nextSeq"`
	Done      bool       `json:"done"`
	Truncated bool       `json:"truncated"`
}

type Session struct {
	ID             string           `json:"id"`
	AgentSessionID string           `json:"agentSessionId"`
	Provider       string           `json:"provider"`
	Name           string           `json:"name,omitempty"`
	Mode           string           `json:"mode"`
	State          string           `json:"state"`
	Activity       string           `json:"activity"`
	TerminalID     string           `json:"terminalId"`
	TaskID         string           `json:"taskId"`
	BranchID       string           `json:"branchId"`
	Resumes        string           `json:"resumes"`
	Cwd            string           `json:"cwd"`
	StartedAt      int64            `json:"startedAt"`
	LastActiveAt   int64            `json:"lastActiveAt"`
	Background     int              `json:"background"`
	LastTool       string           `json:"lastTool,omitempty"`
	LastMessage    string           `json:"lastMessage,omitempty"`
	LastMessageAt  int64            `json:"lastMessageAt,omitempty"`
	Unseen         bool             `json:"unseen"`
	Sandbox        *RunSandboxBadge `json:"sandbox"`
}

type RunSandboxBadge struct {
	Access   string `json:"access"`
	Enforced bool   `json:"enforced"`
	Denials  int    `json:"denials"`
	Last     string `json:"last"`
}

type SessionsResult struct {
	Sessions []Session `json:"sessions"`
}

type SessionLastMessageArgs struct {
	SessionID string `json:"sessionId"`
}

type SessionLastMessageResult struct {
	Text string `json:"text"`
	At   int64  `json:"at"`
	Cut  bool   `json:"cut"`
}

type Launch struct {
	TerminalID string `json:"terminalId"`
	SessionID  string `json:"sessionId"`
	Command    string `json:"command"`
	Cwd        string `json:"cwd"`
}

type BoardChangedEvent struct {
	Refs    bool     `json:"refs"`
	TaskIDs []string `json:"taskIds"`
	History bool     `json:"history"`
}

type HistoryResult struct {
	History []HistoryEntry `json:"history"`
}

type LogEvent struct {
	Kind   string     `json:"kind"`
	ID     string     `json:"id"`
	Chunks []LogChunk `json:"chunks"`
}

type OpenSessionEvent struct {
	TaskID    string `json:"taskId"`
	SessionID string `json:"sessionId"`
}

type CreateTaskArgs struct {
	Title       string                `json:"title"`
	Jira        *Jira                 `json:"jira"`
	LinkText    string                `json:"linkText,omitempty"`
	HostURL     string                `json:"hostUrl"`
	Notes       string                `json:"notes"`
	CodeRepoIDs []string              `json:"codeRepoIds"`
	Bases       map[string]BaseChoice `json:"bases"`
	Day         *string               `json:"day"`
	HostID      string                `json:"hostId,omitempty"`
}

type TaskPatch struct {
	Title     *string        `json:"title"`
	Jira      *Jira          `json:"jira"`
	ClearJira bool           `json:"clearJira"`
	HostURL   *string        `json:"hostUrl"`
	Est       *string        `json:"est"`
	Color     *int           `json:"color"`
	Kind      *string        `json:"kind"`
	Status    *string        `json:"status"`
	Done      *bool          `json:"done"`
	Sandbox   *LaunchSandbox `json:"sandbox"`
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

type SetTaskBranchArgs struct {
	BranchID     string `json:"branchId"`
	Name         string `json:"name"`
	Existing     bool   `json:"existing"`
	DiscardToken string `json:"discardToken"`
}

type RemoveTaskRowArgs struct {
	BranchID     string `json:"branchId"`
	DiscardToken string `json:"discardToken"`
}

type ArchiveTaskArgs struct {
	TaskID        string            `json:"taskId"`
	DiscardTokens map[string]string `json:"discardTokens"`
}

type AckSandboxDenialArgs struct {
	TaskID string `json:"taskId"`
}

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
	TaskID string `json:"taskId"`
}

type LinkTextArgs struct {
	Text string `json:"text"`
}

type LinkReading struct {
	Kind  string `json:"kind"`
	Label string `json:"label"`
}

type HostLinkTarget struct {
	CodeRepoID    string         `json:"codeRepoId"`
	Remote        string         `json:"remote"`
	Branch        string         `json:"branch"`
	HeadOwner     string         `json:"headOwner"`
	Fork          bool           `json:"fork"`
	Author        string         `json:"author"`
	ChangeRequest *ChangeRequest `json:"changeRequest"`
	OnTaskID      string         `json:"onTaskId"`
}

type SetPlanArgs struct {
	Rev   string             `json:"orderRev"`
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

type StartAdHocArgs struct {
	BranchID string `json:"branchId"`
	Provider string `json:"provider"`
}

type StartTaskArgs struct {
	TaskID   string `json:"taskId"`
	Provider string `json:"provider"`
}

type ShelveTaskArgs struct {
	TaskID   string `json:"taskId"`
	Shelf    string `json:"shelf"`
	BeforeID string `json:"beforeId"`
}

type CaptureTaskArgs struct {
	Title string  `json:"title"`
	Link  string  `json:"link,omitempty"`
	Day   *string `json:"day"`
}

type FileNameArgs struct {
	FileName string `json:"fileName"`
}

type SavePlaybookArgs struct {
	FileName string `json:"fileName"`
	Text     string `json:"text"`
	BaseHash string `json:"baseHash"`
}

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

type BeginMergeArgs struct {
	BranchID string `json:"branchId"`
	Target   string `json:"target"`
	Push     bool   `json:"push"`
}

type TaskArgs struct {
	TaskID string `json:"taskId"`
}

type WindowKeyArgs struct {
	WindowKey string `json:"windowKey"`
}

type FileOpen struct {
	Path string `json:"path"`
	Line int    `json:"line,omitempty"`
}

type FilesWindowArgs struct {
	BranchID string `json:"branchId"`
	Path     string `json:"path,omitempty"`
	Line     int    `json:"line,omitempty"`
}

type TaskFileGoToTargetArgs struct {
	BranchID string `json:"branchId"`
	Rev      string `json:"rev"`
	Path     string `json:"path"`
}

type TaskFilesWindowTarget struct {
	TaskID   string    `json:"taskId"`
	BranchID string    `json:"branchId"`
	Open     *FileOpen `json:"open,omitempty"`
}

type ReviewWindowTarget struct {
	TaskID        string `json:"taskId"`
	BranchID      string `json:"branchId"`
	CodeRepoID    string `json:"codeRepoId"`
	GitRepoID     string `json:"gitRepoId"`
	Branch        string `json:"branch"`
	Base          string `json:"base"`
	Worktree      string `json:"worktree"`
	ChangeRequest int    `json:"changeRequest"`
}

type ReviewWorking struct {
	Worktree      string                                 `json:"worktree"`
	Head          string                                 `json:"head"`
	Files         []porcelain.FileChange                 `json:"files"`
	Reviews       map[string]gitsession.ReviewFileStatus `json:"reviews"`
	Promoted      []string                               `json:"promoted"`
	ContentHashes map[string]string                      `json:"contentHashes"`
}

type ReviewWorkingFileReview struct {
	Path           string                 `json:"path"`
	Body           porcelain.FileDiffBody `json:"body"`
	ReviewedRanges []gitreview.LineRange  `json:"reviewedRanges"`
	LineCount      int                    `json:"lineCount"`
	ContentKind    string                 `json:"contentKind"`
}

type ReviewWorkingMarkArgs struct {
	BranchID      string                `json:"branchId"`
	Paths         []string              `json:"paths"`
	Reviewed      bool                  `json:"reviewed"`
	Ranges        []gitreview.LineRange `json:"ranges" genwire:"nullable"`
	ContentHashes map[string]string     `json:"contentHashes,omitempty"`
}

type ReviewWorkingMarkFile struct {
	Path   string                      `json:"path"`
	Review gitsession.ReviewFileStatus `json:"review"`
}

type ReviewWorkingMarkResult struct {
	Files []ReviewWorkingMarkFile `json:"files"`
}

type ReviewWorkingCommentsResult struct {
	Comments []gitsession.CommentEntry `json:"comments"`
}

type ReviewWorkingCommentAddArgs struct {
	BranchID    string              `json:"branchId"`
	Path        string              `json:"path"`
	Range       gitreview.LineRange `json:"range"`
	Body        string              `json:"body"`
	Kind        string              `json:"kind"`
	ContentHash string              `json:"contentHash,omitempty"`
}

type ReviewWorkingDiffArgs struct {
	BranchID string `json:"branchId"`
	Path     string `json:"path"`
}

type ReviewWorkingStampArgs struct {
	BranchID string   `json:"branchId"`
	Paths    []string `json:"paths"`
}

type ReviewWorkingStamp struct {
	Stamp string `json:"stamp"`
}

type RefSync struct {
	Name     string `json:"name"`
	Short    string `json:"short"`
	Local    bool   `json:"local"`
	Twin     string `json:"twin"`
	Ahead    int    `json:"ahead"`
	Behind   int    `json:"behind"`
	State    string `json:"state"`
	Worktree string `json:"worktree"`
}

type ReviewSync struct {
	Remote      string  `json:"remote"`
	LastFetchAt *int64  `json:"lastFetchAt"`
	Branch      RefSync `json:"branch"`
	Base        RefSync `json:"base"`
}

type ReviewUpdateLocalArgs struct {
	BranchID string `json:"branchId"`
	Side     string `json:"side"`
}

type ReviewFetchResult struct {
	Error *RemoteOpError `json:"error"`
}

type ForwardReviewArgs struct {
	BranchID string `json:"branchId"`
	Approve  bool   `json:"approve"`
}

type ForwardReviewResult struct {
	Count int `json:"count"`
}

type TaskReviewComments struct {
	Branches []ReviewBranchComments `json:"branches"`
}

type ReviewBranchComments struct {
	BranchID    string                    `json:"branchId"`
	Repo        string                    `json:"repo"`
	Branch      string                    `json:"branch"`
	GitRepoID   string                    `json:"gitRepoId"`
	Unsent      int                       `json:"unsent"`
	SendBlocked string                    `json:"sendBlocked"`
	Comments    []gitsession.CommentEntry `json:"comments"`
}

type PanelForwardItem struct {
	Key   string `json:"key"`
	Kind  string `json:"kind"`
	Label string `json:"label"`
	At    int64  `json:"at"`
}

type ForwardTarget struct {
	SessionID string `json:"sessionId"`
	Badge     string `json:"badge"`
}

type PanelForward struct {
	Items       []PanelForwardItem `json:"items"`
	Targets     []ForwardTarget    `json:"targets"`
	Unreachable int                `json:"unreachable"`
	Dropped     int                `json:"dropped"`
	Preview     string             `json:"preview"`
}

type PanelForwardFailure struct {
	SessionID string `json:"sessionId"`
	Error     string `json:"error"`
}

type PanelForwardResult struct {
	Sent   []string              `json:"sent"`
	Ended  []string              `json:"ended"`
	Failed []PanelForwardFailure `json:"failed"`
}

type ReviewForwardText struct {
	Text string `json:"text"`
}

type ReadLogArgs struct {
	Kind     string `json:"kind"`
	ID       string `json:"id"`
	AfterSeq int    `json:"afterSeq"`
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

type StartBranchArgs struct {
	BranchID string `json:"branchId"`
	Message  string `json:"message"`
}

type SendArgs struct {
	SessionID string `json:"sessionId"`
	Message   string `json:"message"`
}

type FocusSessionArgs struct {
	SessionID string `json:"sessionId"`
	TaskID    string `json:"taskId"`
}

type BaseChoice struct {
	Ref      string `json:"ref"`
	BranchID string `json:"branchId"`
}

type SetBranchTempArgs struct {
	BranchID string `json:"branchId"`
	Temp     bool   `json:"temp"`
}

type SetBranchBaseArgs struct {
	BranchID string     `json:"branchId"`
	Base     BaseChoice `json:"base"`
}

type OntoArgs struct {
	BranchID  string      `json:"branchId"`
	Onto      *BaseChoice `json:"onto"`
	QueueWith string      `json:"queueWith"`
	Push      bool        `json:"push"`
	Autostash bool        `json:"autostash"`
}

type RebaseStackItem struct {
	BranchID string `json:"branchId"`
	Name     string `json:"name"`
	Worktree string `json:"worktree"`
	OntoRef  string `json:"ontoRef"`
}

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

type AskArgs struct {
	BranchID  string      `json:"branchId"`
	Request   string      `json:"request"`
	Onto      *BaseChoice `json:"onto"`
	QueueWith string      `json:"queueWith"`
	Push      bool        `json:"push"`
	Autostash bool        `json:"autostash"`
	Message   string      `json:"message"`
}

type AskResult struct {
	Delivered bool `json:"delivered"`
	NoOp      bool `json:"noOp"`
}

type RepoBranchesArgs struct {
	CodeRepoID string `json:"codeRepoId"`
	BranchID   string `json:"branchId"`
}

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

type Artifact struct {
	ID        string          `json:"id"`
	Kind      string          `json:"kind"`
	Title     string          `json:"title"`
	URL       string          `json:"url"`
	Ref       string          `json:"ref"`
	Status    string          `json:"status"`
	Repo      string          `json:"repo"`
	Source    string          `json:"source"`
	SessionID string          `json:"sessionId"`
	CreatedAt int64           `json:"createdAt"`
	FoundIn   []ArtifactFound `json:"foundIn,omitempty"`
	Category  string          `json:"category"`
	Face      LinkFace        `json:"face"`
}

type LinkFace struct {
	Host      string `json:"host"`
	HostKind  string `json:"hostKind"`
	Primary   string `json:"primary"`
	Mono      bool   `json:"mono"`
	Secondary string `json:"secondary"`
}

type ArtifactFound struct {
	HandoverID string `json:"handoverId"`
	State      string `json:"state"`
	FromStep   string `json:"fromStep"`
	ToStep     string `json:"toStep"`
	FromTask   string `json:"fromTask"`
	CreatedAt  int64  `json:"createdAt"`
}

type ArtifactGap struct {
	Source string `json:"source"`
	Repo   string `json:"repo"`
}

type ArtifactsResult struct {
	Artifacts []Artifact    `json:"artifacts"`
	Gaps      []ArtifactGap `json:"gaps"`
}

type AddLinkArgs struct {
	TaskID string `json:"taskId"`
	Text   string `json:"text"`
}

type EditLinkArgs struct {
	TaskID string `json:"taskId"`
	Slot   string `json:"slot"`
	ID     string `json:"id"`
	Text   string `json:"text"`
	Kind   string `json:"kind"`
}

type LinkResult struct {
	Filed    string    `json:"filed"`
	Kind     string    `json:"kind"`
	Artifact *Artifact `json:"artifact"`
}

type RemoveArtifactArgs struct {
	TaskID string `json:"taskId"`
	ID     string `json:"id"`
}

type DismissFoundLinkArgs struct {
	TaskID string `json:"taskId"`
	URL    string `json:"url"`
}

const ChannelBoard = "kira:adetask:board"
const ChannelWorkflows = "kira:adetask:workflows"
const ChannelRepos = "kira:adetask:repos"
const ChannelLog = "kira:adetask:log"
const ChannelSessions = "kira:adetask:sessions"
const ChannelOpenSession = "kira:adetask:openSession"
const ChannelFilesOpen = "kira:adetask:filesOpen"
const ChannelReviewAgent = "kira:adetask:reviewAgent"
const ChannelReview = "kira:adetask:review"
const ChannelDbAudit = "kira:adetask:dbAudit"
const MaxTaskNameBytes = 500
const SandboxWrite = "write"
const SandboxRead = "read"
const SandboxOff = "off"
const SandboxNetworkOn = "on"
const SandboxNetworkOff = "off"
const SandboxNetworkAllowlist = "allowlist"
const SandboxEnforced = "enforced"
const SandboxAdvisory = "advisory"
const ReviewPhaseWaiting = "waiting"
const ReviewPhaseSent = "sent"
const ReviewPhaseWorking = "working"
const ReviewPhaseStuck = "stuck"
const ReviewPhaseDone = "done"
const OrchestratorLive = "live"
const OrchestratorBusy = "busy"
const OrchestratorOff = "off"
const EventStepsSet = "steps.set"
const EventStepEnter = "step.enter"
const EventStepGoto = "step.goto"
const EventStepFinish = "step.finish"
const EventWorkflowPick = "workflow.pick"
const EventStatusSet = "status.set"
const EventMessage = "message"
const EventDivergence = "divergence"
const EventSpawn = "spawn"
const EventRestart = "restart"
const EventStopReminder = "stop.reminder"
const EventAutoAccept = "auto.accept"
const EventKindChange = "kind.change"
const EventPush = "push"
const EventSessionStart = "session.start"
const EventSessionEnd = "session.end"
const EventSessionFinished = "session.finished"
const EventSessionInput = "session.input"
const EventSessionCompact = "session.compact"
const EventReminderSent = "reminder.sent"
const EventPROpen = "pr.open"
const EventPRMerge = "pr.merge"
const EventPRChange = "pr.change"
const EventCIChange = "ci.change"
const SessionClosed = "closed"
const SessionExited = "exited"
const SessionCrashed = "crashed"
const CIPassed = "passed"
const CIFailed = "failed"
const PRClosed = "closed"
const PRApproved = "approved"
const PRChangesRequested = "changesRequested"
const CauseTaskCreate = "task.create"
const ReminderStep = "step"
const ReminderSync = "sync"
const ReminderCompact = "compact"
const EventSandboxDenied = "sandbox.denied"
const EventSandboxSet = "sandbox.set"
const EventSandboxAck = "sandbox.ack"
const DecisionAccept = "accept"
const DecisionSendBack = "sendBack"
const DecisionSkip = "skip"
const DecisionDivergence = "divergence"
const MarkCurrent = "current"
const MarkDone = "done"
const MarkPartial = "partial"
const MarkFailed = "failed"
const MarkSkipped = "skipped"
const MarkAdded = "added"
const MarkPending = "pending"
const ServiceRunning = "running"
const ServiceStopped = "stopped"
const ServiceNoWorktree = "noWorktree"
const ServiceInvalid = "invalid"
const ShelfLater = "later"
const ShelfBacklog = "backlog"
const RequestRebase = "rebase"
const RequestQueue = "queue"
const RequestChangeBase = "changeBase"
const RequestReview = "review"
const RequestApprove = "approve"
const RequestCIFailed = "ciFailed"
const RequestChangesRequested = "changesRequested"
const RequestApproved = "approved"
const RequestConflicts = "conflicts"
const MailQueued = "queued"
const MailHeld = "held"
const MailSent = "sent"
const MailUnconfirmed = "unconfirmed"
const MailDelivered = "delivered"
