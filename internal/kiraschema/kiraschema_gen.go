// Code generated from the schemas of kira.db and data.db; DO NOT EDIT.

package kiraschema

// AdeBranchMarks names table ade_branch_marks.
var AdeBranchMarks = struct {
	Table     string
	BranchID  string
	Kind      string
	Name      string
	MergedTip string
	Recorded  string
	UpdatedAt string
}{
	Table:     "ade_branch_marks",
	BranchID:  "branch_id",
	Kind:      "kind",
	Name:      "name",
	MergedTip: "merged_tip",
	Recorded:  "recorded",
	UpdatedAt: "updated_at",
}

// AdeDbAudit names table ade_db_audit.
var AdeDbAudit = struct {
	Table              string
	ID                 string
	TaskID             string
	CallID             string
	Kind               string
	StartedMs          string
	EndedMs            string
	StatementLen       string
	StatementWithheld  string
	StatementTruncated string
	SessionID          string
	StepID             string
	RunID              string
	Status             string
	Tool               string
	ConnectionID       string
	ConnectionName     string
	Mode               string
	Target             string
	Subject            string
	Reason             string
	Stage              string
	ExemptionJSON      string
	Statement          string
	Summary            string
	Error              string
}{
	Table:              "ade_db_audit",
	ID:                 "id",
	TaskID:             "task_id",
	CallID:             "call_id",
	Kind:               "kind",
	StartedMs:          "started_ms",
	EndedMs:            "ended_ms",
	StatementLen:       "statement_len",
	StatementWithheld:  "statement_withheld",
	StatementTruncated: "statement_truncated",
	SessionID:          "session_id",
	StepID:             "step_id",
	RunID:              "run_id",
	Status:             "status",
	Tool:               "tool",
	ConnectionID:       "connection_id",
	ConnectionName:     "connection_name",
	Mode:               "mode",
	Target:             "target",
	Subject:            "subject",
	Reason:             "reason",
	Stage:              "stage",
	ExemptionJSON:      "exemption_json",
	Statement:          "statement",
	Summary:            "summary",
	Error:              "error",
}

// AdeEnvState names table ade_env_state.
var AdeEnvState = struct {
	Table      string
	CodeRepoID string
	Env        string
	Sha        string
	PrevSha    string
	Error      string
	CheckedAt  string
}{
	Table:      "ade_env_state",
	CodeRepoID: "code_repo_id",
	Env:        "env",
	Sha:        "sha",
	PrevSha:    "prev_sha",
	Error:      "error",
	CheckedAt:  "checked_at",
}

// AdeFolders names table ade_folders.
var AdeFolders = struct {
	Table  string
	Path   string
	Watch  string
	Hidden string
}{
	Table:  "ade_folders",
	Path:   "path",
	Watch:  "watch",
	Hidden: "hidden",
}

// AdeLogChunks names table ade_log_chunks.
var AdeLogChunks = struct {
	Table  string
	Kind   string
	ID     string
	Seq    string
	At     string
	Stream string
	Text   string
}{
	Table:  "ade_log_chunks",
	Kind:   "kind",
	ID:     "id",
	Seq:    "seq",
	At:     "at",
	Stream: "stream",
	Text:   "text",
}

// AdeLogs names table ade_logs.
var AdeLogs = struct {
	Table     string
	Kind      string
	ID        string
	TaskID    string
	NextSeq   string
	Bytes     string
	Truncated string
}{
	Table:     "ade_logs",
	Kind:      "kind",
	ID:        "id",
	TaskID:    "task_id",
	NextSeq:   "next_seq",
	Bytes:     "bytes",
	Truncated: "truncated",
}

// AdeRepoConfig names table ade_repo_config.
var AdeRepoConfig = struct {
	Table      string
	CodeRepoID string
	Source     string
}{
	Table:      "ade_repo_config",
	CodeRepoID: "code_repo_id",
	Source:     "source",
}

// AdeReviewWindows names table ade_review_windows.
var AdeReviewWindows = struct {
	Table     string
	WindowKey string
	TaskID    string
	BranchID  string
	CreatedAt string
}{
	Table:     "ade_review_windows",
	WindowKey: "window_key",
	TaskID:    "task_id",
	BranchID:  "branch_id",
	CreatedAt: "created_at",
}

// AdeSessionSandbox names table ade_session_sandbox.
var AdeSessionSandbox = struct {
	Table       string
	SessionID   string
	Access      string
	Enforced    string
	DenialCount string
	Reason      string
	Profile     string
	PolicyJSON  string
	DenialsJSON string
}{
	Table:       "ade_session_sandbox",
	SessionID:   "session_id",
	Access:      "access",
	Enforced:    "enforced",
	DenialCount: "denial_count",
	Reason:      "reason",
	Profile:     "profile",
	PolicyJSON:  "policy_json",
	DenialsJSON: "denials_json",
}

// AdeSessions names table ade_sessions.
var AdeSessions = struct {
	Table          string
	ID             string
	TaskID         string
	Mode           string
	State          string
	StartedAt      string
	LastActiveAt   string
	TerminalID     string
	Provider       string
	BranchID       string
	Resumes        string
	AgentSessionID string
	Cwd            string
	UnseenAt       string
	RestorePending string
	RestoreWorking string
	Name           string
	Model          string
	Effort         string
	LastTool       string
	LastToolAt     string
	LastMessage    string
	LastMessageAt  string
}{
	Table:          "ade_sessions",
	ID:             "id",
	TaskID:         "task_id",
	Mode:           "mode",
	State:          "state",
	StartedAt:      "started_at",
	LastActiveAt:   "last_active_at",
	TerminalID:     "terminal_id",
	Provider:       "provider",
	BranchID:       "branch_id",
	Resumes:        "resumes",
	AgentSessionID: "agent_session_id",
	Cwd:            "cwd",
	UnseenAt:       "unseen_at",
	RestorePending: "restore_pending",
	RestoreWorking: "restore_working",
	Name:           "name",
	Model:          "model",
	Effort:         "effort",
	LastTool:       "last_tool",
	LastToolAt:     "last_tool_at",
	LastMessage:    "last_message",
	LastMessageAt:  "last_message_at",
}

// AdeTaskArtifacts names table ade_task_artifacts.
var AdeTaskArtifacts = struct {
	Table     string
	ID        string
	TaskID    string
	Kind      string
	Source    string
	CreatedAt string
	UpdatedAt string
	Title     string
	URL       string
	Ref       string
	StepID    string
	RunID     string
	SessionID string
}{
	Table:     "ade_task_artifacts",
	ID:        "id",
	TaskID:    "task_id",
	Kind:      "kind",
	Source:    "source",
	CreatedAt: "created_at",
	UpdatedAt: "updated_at",
	Title:     "title",
	URL:       "url",
	Ref:       "ref",
	StepID:    "step_id",
	RunID:     "run_id",
	SessionID: "session_id",
}

// AdeTaskBranches names table ade_task_branches.
var AdeTaskBranches = struct {
	Table           string
	ID              string
	TaskID          string
	CodeRepoID      string
	Kind            string
	Origin          string
	Position        string
	HadCommits      string
	AddedAt         string
	MergedAt        string
	ArchivedAt      string
	Name            string
	Base            string
	QueuedAfter     string
	BaseBranchID    string
	BasePendingFrom string
	WorktreeDir     string
	CrNumber        string
	CrTitle         string
	CrState         string
	CrURL           string
	ReviewComments  string
	Adopted         string
	MergedTip       string
	BaseInferred    string
	Temp            string
}{
	Table:           "ade_task_branches",
	ID:              "id",
	TaskID:          "task_id",
	CodeRepoID:      "code_repo_id",
	Kind:            "kind",
	Origin:          "origin",
	Position:        "position",
	HadCommits:      "had_commits",
	AddedAt:         "added_at",
	MergedAt:        "merged_at",
	ArchivedAt:      "archived_at",
	Name:            "name",
	Base:            "base",
	QueuedAfter:     "queued_after",
	BaseBranchID:    "base_branch_id",
	BasePendingFrom: "base_pending_from",
	WorktreeDir:     "worktree_dir",
	CrNumber:        "cr_number",
	CrTitle:         "cr_title",
	CrState:         "cr_state",
	CrURL:           "cr_url",
	ReviewComments:  "review_comments",
	Adopted:         "adopted",
	MergedTip:       "merged_tip",
	BaseInferred:    "base_inferred",
	Temp:            "temp",
}

// AdeTaskEvents names table ade_task_events.
var AdeTaskEvents = struct {
	Table        string
	ID           string
	TaskID       string
	At           string
	Kind         string
	ActorRole    string
	ActorSession string
	ActorName    string
	Data         string
	DeliveredAt  string
	SentAt       string
	MailRef      string
}{
	Table:        "ade_task_events",
	ID:           "id",
	TaskID:       "task_id",
	At:           "at",
	Kind:         "kind",
	ActorRole:    "actor_role",
	ActorSession: "actor_session",
	ActorName:    "actor_name",
	Data:         "data",
	DeliveredAt:  "delivered_at",
	SentAt:       "sent_at",
	MailRef:      "mail_ref",
}

// AdeTaskFoundLinkDismissals names table ade_task_found_link_dismissals.
var AdeTaskFoundLinkDismissals = struct {
	Table     string
	TaskID    string
	URL       string
	CreatedAt string
}{
	Table:     "ade_task_found_link_dismissals",
	TaskID:    "task_id",
	URL:       "url",
	CreatedAt: "created_at",
}

// AdeTaskHandovers names table ade_task_handovers.
var AdeTaskHandovers = struct {
	Table          string
	ID             string
	TaskID         string
	Source         string
	State          string
	Finished       string
	Dismissed      string
	Edited         string
	CreatedAt      string
	UpdatedAt      string
	FromStepID     string
	FromStepName   string
	ToStepID       string
	ToStepName     string
	SessionID      string
	Body           string
	FromTaskID     string
	RelPath        string
	TargetBranchID string
}{
	Table:          "ade_task_handovers",
	ID:             "id",
	TaskID:         "task_id",
	Source:         "source",
	State:          "state",
	Finished:       "finished",
	Dismissed:      "dismissed",
	Edited:         "edited",
	CreatedAt:      "created_at",
	UpdatedAt:      "updated_at",
	FromStepID:     "from_step_id",
	FromStepName:   "from_step_name",
	ToStepID:       "to_step_id",
	ToStepName:     "to_step_name",
	SessionID:      "session_id",
	Body:           "body",
	FromTaskID:     "from_task_id",
	RelPath:        "rel_path",
	TargetBranchID: "target_branch_id",
}

// AdeTaskPlan names table ade_task_plan.
var AdeTaskPlan = struct {
	Table    string
	TaskID   string
	Position string
	Backlog  string
	Day      string
}{
	Table:    "ade_task_plan",
	TaskID:   "task_id",
	Position: "position",
	Backlog:  "backlog",
	Day:      "day",
}

// AdeTasks names table ade_tasks.
var AdeTasks = struct {
	Table          string
	ID             string
	Kind           string
	Color          string
	CreatedAt      string
	ArchivedAt     string
	Title          string
	Owner          string
	JiraKey        string
	JiraURL        string
	HostURL        string
	Est            string
	ParentID       string
	HostID         string
	DoneAt         string
	SandboxAccess  string
	SandboxHarden  string
	SandboxNetwork string
	SandboxHosts   string
}{
	Table:          "ade_tasks",
	ID:             "id",
	Kind:           "kind",
	Color:          "color",
	CreatedAt:      "created_at",
	ArchivedAt:     "archived_at",
	Title:          "title",
	Owner:          "owner",
	JiraKey:        "jira_key",
	JiraURL:        "jira_url",
	HostURL:        "host_url",
	Est:            "est",
	ParentID:       "parent_id",
	HostID:         "host_id",
	DoneAt:         "done_at",
	SandboxAccess:  "sandbox_access",
	SandboxHarden:  "sandbox_harden",
	SandboxNetwork: "sandbox_network",
	SandboxHosts:   "sandbox_hosts",
}

// AdeTrackedItems names table ade_tracked_items.
var AdeTrackedItems = struct {
	Table       string
	TaskID      string
	ItemKey     string
	CurrentJSON string
}{
	Table:       "ade_tracked_items",
	TaskID:      "task_id",
	ItemKey:     "item_key",
	CurrentJSON: "current_json",
}

// AdeWorktreeSetup names table ade_worktree_setup.
var AdeWorktreeSetup = struct {
	Table      string
	BranchID   string
	State      string
	StartedAt  string
	FinishedAt string
	ExitCode   string
	Note       string
}{
	Table:      "ade_worktree_setup",
	BranchID:   "branch_id",
	State:      "state",
	StartedAt:  "started_at",
	FinishedAt: "finished_at",
	ExitCode:   "exit_code",
	Note:       "note",
}

// APICollections names table api_collections.
var APICollections = struct {
	Table             string
	ID                string
	Name              string
	SortOrder         string
	VariablesPromoted string
	Stem              string
	CreatedAt         string
	UpdatedAt         string
	OriginJSON        string
}{
	Table:             "api_collections",
	ID:                "id",
	Name:              "name",
	SortOrder:         "sort_order",
	VariablesPromoted: "variables_promoted",
	Stem:              "stem",
	CreatedAt:         "created_at",
	UpdatedAt:         "updated_at",
	OriginJSON:        "origin_json",
}

// APIGrpcHistory names table api_grpc_history.
var APIGrpcHistory = struct {
	Table         string
	ID            string
	ItemID        string
	TabID         string
	ScopeKey      string
	CalledAt      string
	Streaming     string
	Code          string
	ElapsedMs     string
	MessageCount  string
	MessageBytes  string
	StoredBytes   string
	Target        string
	Method        string
	Environment   string
	CodeName      string
	StatusMessage string
	SnapshotJSON  string
}{
	Table:         "api_grpc_history",
	ID:            "id",
	ItemID:        "item_id",
	TabID:         "tab_id",
	ScopeKey:      "scope_key",
	CalledAt:      "called_at",
	Streaming:     "streaming",
	Code:          "code",
	ElapsedMs:     "elapsed_ms",
	MessageCount:  "message_count",
	MessageBytes:  "message_bytes",
	StoredBytes:   "stored_bytes",
	Target:        "target",
	Method:        "method",
	Environment:   "environment",
	CodeName:      "code_name",
	StatusMessage: "status_message",
	SnapshotJSON:  "snapshot_json",
}

// APIItems names table api_items.
var APIItems = struct {
	Table        string
	ID           string
	CollectionID string
	ParentID     string
	Kind         string
	Protocol     string
	Name         string
	SortOrder    string
	Method       string
	URL          string
	ItemKey      string
	CreatedAt    string
	UpdatedAt    string
	RequestJSON  string
	OriginJSON   string
}{
	Table:        "api_items",
	ID:           "id",
	CollectionID: "collection_id",
	ParentID:     "parent_id",
	Kind:         "kind",
	Protocol:     "protocol",
	Name:         "name",
	SortOrder:    "sort_order",
	Method:       "method",
	URL:          "url",
	ItemKey:      "item_key",
	CreatedAt:    "created_at",
	UpdatedAt:    "updated_at",
	RequestJSON:  "request_json",
	OriginJSON:   "origin_json",
}

// APIResponseHistory names table api_response_history.
var APIResponseHistory = struct {
	Table        string
	ID           string
	ItemID       string
	TabID        string
	ScopeKey     string
	SentAt       string
	Status       string
	ElapsedMs    string
	BodyBytes    string
	StoredBytes  string
	Method       string
	URL          string
	Environment  string
	StatusText   string
	SnapshotJSON string
}{
	Table:        "api_response_history",
	ID:           "id",
	ItemID:       "item_id",
	TabID:        "tab_id",
	ScopeKey:     "scope_key",
	SentAt:       "sent_at",
	Status:       "status",
	ElapsedMs:    "elapsed_ms",
	BodyBytes:    "body_bytes",
	StoredBytes:  "stored_bytes",
	Method:       "method",
	URL:          "url",
	Environment:  "environment",
	StatusText:   "status_text",
	SnapshotJSON: "snapshot_json",
}

// APIVariableHistory names table api_variable_history.
var APIVariableHistory = struct {
	Table       string
	ID          string
	VariableID  string
	IsSecret    string
	RecordedAt  string
	Value       string
	SecretValue string
}{
	Table:       "api_variable_history",
	ID:          "id",
	VariableID:  "variable_id",
	IsSecret:    "is_secret",
	RecordedAt:  "recorded_at",
	Value:       "value",
	SecretValue: "secret_value",
}

// APIVariables names table api_variables.
var APIVariables = struct {
	Table        string
	ID           string
	CollectionID string
	Name         string
	SortOrder    string
	IsSecret     string
	Value        string
	Description  string
	SecretRef    string
	CreatedAt    string
	UpdatedAt    string
}{
	Table:        "api_variables",
	ID:           "id",
	CollectionID: "collection_id",
	Name:         "name",
	SortOrder:    "sort_order",
	IsSecret:     "is_secret",
	Value:        "value",
	Description:  "description",
	SecretRef:    "secret_ref",
	CreatedAt:    "created_at",
	UpdatedAt:    "updated_at",
}

// CodeRepos names table code_repos.
var CodeRepos = struct {
	Table     string
	ID        string
	Name      string
	Root      string
	RepoID    string
	SortOrder string
	Color     string
	Hidden    string
	HiddenRev string
	CreatedAt string
}{
	Table:     "code_repos",
	ID:        "id",
	Name:      "name",
	Root:      "root",
	RepoID:    "repo_id",
	SortOrder: "sort_order",
	Color:     "color",
	Hidden:    "hidden",
	HiddenRev: "hidden_rev",
	CreatedAt: "created_at",
}

// ConfigLastValid names table config_last_valid.
var ConfigLastValid = struct {
	Table      string
	Folder     string
	File       string
	ValueJSON  string
	RecordedAt string
}{
	Table:      "config_last_valid",
	Folder:     "folder",
	File:       "file",
	ValueJSON:  "value_json",
	RecordedAt: "recorded_at",
}

// ConnectionFilterHistory names table connection_filter_history.
var ConnectionFilterHistory = struct {
	Table        string
	ID           string
	ConnectionID string
	Path         string
	UsedAt       string
	WhereText    string
	OrderByJSON  string
}{
	Table:        "connection_filter_history",
	ID:           "id",
	ConnectionID: "connection_id",
	Path:         "path",
	UsedAt:       "used_at",
	WhereText:    "where_text",
	OrderByJSON:  "order_by_json",
}

// ConnectionMaskReviewed names table connection_mask_reviewed.
var ConnectionMaskReviewed = struct {
	Table        string
	ConnectionID string
	ColumnRef    string
}{
	Table:        "connection_mask_reviewed",
	ConnectionID: "connection_id",
	ColumnRef:    "column_ref",
}

// ConnectionMaskRules names table connection_mask_rules.
var ConnectionMaskRules = struct {
	Table        string
	ID           string
	ConnectionID string
	TableName    string
	ColumnName   string
	MaskKind     string
	KeepHint     string
	Correlate    string
	CreatedAt    string
	UpdatedAt    string
}{
	Table:        "connection_mask_rules",
	ID:           "id",
	ConnectionID: "connection_id",
	TableName:    "table_name",
	ColumnName:   "column_name",
	MaskKind:     "mask_kind",
	KeepHint:     "keep_hint",
	Correlate:    "correlate",
	CreatedAt:    "created_at",
	UpdatedAt:    "updated_at",
}

// ConnectionMetadataCache names table connection_metadata_cache.
var ConnectionMetadataCache = struct {
	Table        string
	ConnectionID string
	Path         string
	Kind         string
	FetchedAt    string
	Etag         string
	PayloadJSON  string
}{
	Table:        "connection_metadata_cache",
	ConnectionID: "connection_id",
	Path:         "path",
	Kind:         "kind",
	FetchedAt:    "fetched_at",
	Etag:         "etag",
	PayloadJSON:  "payload_json",
}

// ConnectionSavedQueries names table connection_saved_queries.
var ConnectionSavedQueries = struct {
	Table        string
	ID           string
	ConnectionID string
	Path         string
	Name         string
	Kind         string
	Pinned       string
	CreatedAt    string
	UsedAt       string
	Body         string
}{
	Table:        "connection_saved_queries",
	ID:           "id",
	ConnectionID: "connection_id",
	Path:         "path",
	Name:         "name",
	Kind:         "kind",
	Pinned:       "pinned",
	CreatedAt:    "created_at",
	UsedAt:       "used_at",
	Body:         "body",
}

// Connections names table connections.
var Connections = struct {
	Table                  string
	ID                     string
	Name                   string
	Kind                   string
	Mode                   string
	Color                  string
	SortOrder              string
	ReadOnly               string
	Host                   string
	Port                   string
	Database               string
	Username               string
	Stem                   string
	Preconnect             string
	PreconnectSidecar      string
	PreconnectDelaySec     string
	AutoExplain            string
	ThrottlePerSec         string
	MCPEnabled             string
	MCPAutoExplain         string
	MCPReadMode            string
	MCPWriteMode           string
	MCPDdlMode             string
	MCPMaskedMode          string
	MCPReviewRead          string
	MCPReviewWrite         string
	MCPReviewDdl           string
	MCPReviewMasked        string
	MCPStatementTimeoutSec string
	MaskReviewOn           string
	MaskCorrelationKey     string
	CreatedAt              string
	UpdatedAt              string
	MCPDescription         string
	OptionsJSON            string
	MCPTablesJSON          string
	ConfigJSON             string
	ExplainThresholdRows   string
	MCPHeld                string
	MCPQueriesHold         string
}{
	Table:                  "connections",
	ID:                     "id",
	Name:                   "name",
	Kind:                   "kind",
	Mode:                   "mode",
	Color:                  "color",
	SortOrder:              "sort_order",
	ReadOnly:               "read_only",
	Host:                   "host",
	Port:                   "port",
	Database:               "database",
	Username:               "username",
	Stem:                   "stem",
	Preconnect:             "preconnect",
	PreconnectSidecar:      "preconnect_sidecar",
	PreconnectDelaySec:     "preconnect_delay_sec",
	AutoExplain:            "auto_explain",
	ThrottlePerSec:         "throttle_per_sec",
	MCPEnabled:             "mcp_enabled",
	MCPAutoExplain:         "mcp_auto_explain",
	MCPReadMode:            "mcp_read_mode",
	MCPWriteMode:           "mcp_write_mode",
	MCPDdlMode:             "mcp_ddl_mode",
	MCPMaskedMode:          "mcp_masked_mode",
	MCPReviewRead:          "mcp_review_read",
	MCPReviewWrite:         "mcp_review_write",
	MCPReviewDdl:           "mcp_review_ddl",
	MCPReviewMasked:        "mcp_review_masked",
	MCPStatementTimeoutSec: "mcp_statement_timeout_sec",
	MaskReviewOn:           "mask_review_on",
	MaskCorrelationKey:     "mask_correlation_key",
	CreatedAt:              "created_at",
	UpdatedAt:              "updated_at",
	MCPDescription:         "mcp_description",
	OptionsJSON:            "options_json",
	MCPTablesJSON:          "mcp_tables_json",
	ConfigJSON:             "config_json",
	ExplainThresholdRows:   "explain_threshold_rows",
	MCPHeld:                "mcp_held",
	MCPQueriesHold:         "mcp_queries_hold",
}

// DockerRestoreContainers names table docker_restore_containers.
var DockerRestoreContainers = struct {
	Table            string
	EngineID         string
	ContainerID      string
	AddedAt          string
	StoppedSeenAt    string
	Name             string
	Image            string
	ComposeProject   string
	ComposeService   string
	ComposeDependsOn string
	RestartPolicy    string
}{
	Table:            "docker_restore_containers",
	EngineID:         "engine_id",
	ContainerID:      "container_id",
	AddedAt:          "added_at",
	StoppedSeenAt:    "stopped_seen_at",
	Name:             "name",
	Image:            "image",
	ComposeProject:   "compose_project",
	ComposeService:   "compose_service",
	ComposeDependsOn: "compose_depends_on",
	RestartPolicy:    "restart_policy",
}

// DockerRestoreEngines names table docker_restore_engines.
var DockerRestoreEngines = struct {
	Table      string
	EngineID   string
	State      string
	BootAt     string
	DetectedAt string
	UpdatedAt  string
	Context    string
	Host       string
	BootID     string
}{
	Table:      "docker_restore_engines",
	EngineID:   "engine_id",
	State:      "state",
	BootAt:     "boot_at",
	DetectedAt: "detected_at",
	UpdatedAt:  "updated_at",
	Context:    "context",
	Host:       "host",
	BootID:     "boot_id",
}

// EnvironmentVariableHistory names table environment_variable_history.
var EnvironmentVariableHistory = struct {
	Table       string
	ID          string
	VariableID  string
	IsSecret    string
	RecordedAt  string
	Value       string
	SecretValue string
}{
	Table:       "environment_variable_history",
	ID:          "id",
	VariableID:  "variable_id",
	IsSecret:    "is_secret",
	RecordedAt:  "recorded_at",
	Value:       "value",
	SecretValue: "secret_value",
}

// EnvironmentVariables names table environment_variables.
var EnvironmentVariables = struct {
	Table         string
	ID            string
	EnvironmentID string
	Name          string
	SortOrder     string
	IsSecret      string
	Value         string
	Description   string
	SecretRef     string
	CreatedAt     string
	UpdatedAt     string
}{
	Table:         "environment_variables",
	ID:            "id",
	EnvironmentID: "environment_id",
	Name:          "name",
	SortOrder:     "sort_order",
	IsSecret:      "is_secret",
	Value:         "value",
	Description:   "description",
	SecretRef:     "secret_ref",
	CreatedAt:     "created_at",
	UpdatedAt:     "updated_at",
}

// Environments names table environments.
var Environments = struct {
	Table       string
	ID          string
	Name        string
	Description string
	Color       string
	Stem        string
	SortOrder   string
	IsActive    string
	CreatedAt   string
	UpdatedAt   string
}{
	Table:       "environments",
	ID:          "id",
	Name:        "name",
	Description: "description",
	Color:       "color",
	Stem:        "stem",
	SortOrder:   "sort_order",
	IsActive:    "is_active",
	CreatedAt:   "created_at",
	UpdatedAt:   "updated_at",
}

// FileHandlerPrevious names table file_handler_previous.
var FileHandlerPrevious = struct {
	Table    string
	Ext      string
	AppPath  string
	BundleID string
	SavedAt  string
}{
	Table:    "file_handler_previous",
	Ext:      "ext",
	AppPath:  "app_path",
	BundleID: "bundle_id",
	SavedAt:  "saved_at",
}

// GitHostChangeRequests names table git_host_change_requests.
var GitHostChangeRequests = struct {
	Table          string
	RepoKey        string
	Number         string
	Draft          string
	UpdatedAt      string
	SyncedAt       string
	NodeID         string
	HeadRef        string
	HeadOwner      string
	HeadSha        string
	BaseRef        string
	State          string
	Title          string
	URL            string
	ReviewDecision string
	ChecksState    string
	Mergeable      string
	AutoMerge      string
	CommentCount   string
	ReviewCount    string
}{
	Table:          "git_host_change_requests",
	RepoKey:        "repo_key",
	Number:         "number",
	Draft:          "draft",
	UpdatedAt:      "updated_at",
	SyncedAt:       "synced_at",
	NodeID:         "node_id",
	HeadRef:        "head_ref",
	HeadOwner:      "head_owner",
	HeadSha:        "head_sha",
	BaseRef:        "base_ref",
	State:          "state",
	Title:          "title",
	URL:            "url",
	ReviewDecision: "review_decision",
	ChecksState:    "checks_state",
	Mergeable:      "mergeable",
	AutoMerge:      "auto_merge",
	CommentCount:   "comment_count",
	ReviewCount:    "review_count",
}

// GitHostSyncState names table git_host_sync_state.
var GitHostSyncState = struct {
	Table              string
	RepoKey            string
	BackfillComplete   string
	SchemaVersion      string
	WatermarkUpdatedAt string
	LastFullSyncAt     string
	LastDeltaAt        string
	LastChecksAt       string
	UpdatedAt          string
	DeltaFloor         string
	Account            string
	Etag               string
	BackfillCursor     string
}{
	Table:              "git_host_sync_state",
	RepoKey:            "repo_key",
	BackfillComplete:   "backfill_complete",
	SchemaVersion:      "schema_version",
	WatermarkUpdatedAt: "watermark_updated_at",
	LastFullSyncAt:     "last_full_sync_at",
	LastDeltaAt:        "last_delta_at",
	LastChecksAt:       "last_checks_at",
	UpdatedAt:          "updated_at",
	DeltaFloor:         "delta_floor",
	Account:            "account",
	Etag:               "etag",
	BackfillCursor:     "backfill_cursor",
}

// HostGitOps names table host_git_ops.
var HostGitOps = struct {
	Table     string
	HostID    string
	RunnerVer string
	OpID      string
	Op        string
	RepoID    string
	Branch    string
	State     string
	Reason    string
	Replayed  string
	CreatedMs string
	DoneMs    string
}{
	Table:     "host_git_ops",
	HostID:    "host_id",
	RunnerVer: "runner_ver",
	OpID:      "op_id",
	Op:        "op",
	RepoID:    "repo_id",
	Branch:    "branch",
	State:     "state",
	Reason:    "reason",
	Replayed:  "replayed",
	CreatedMs: "created_ms",
	DoneMs:    "done_ms",
}

// Hosts names table hosts.
var Hosts = struct {
	Table     string
	ID        string
	Name      string
	Kind      string
	Image     string
	SeedDepth string
	CreatedAt string
	UpdatedAt string
}{
	Table:     "hosts",
	ID:        "id",
	Name:      "name",
	Kind:      "kind",
	Image:     "image",
	SeedDepth: "seed_depth",
	CreatedAt: "created_at",
	UpdatedAt: "updated_at",
}

// MobileDevices names table mobile_devices.
var MobileDevices = struct {
	Table         string
	ID            string
	Label         string
	UserAgent     string
	TokenHash     string
	TokenSalt     string
	CreatedAt     string
	LastSeenAt    string
	LastIP        string
	RevokedAt     string
	CanWrite      string
	CanAgentInput string
	ExpiresAt     string
}{
	Table:         "mobile_devices",
	ID:            "id",
	Label:         "label",
	UserAgent:     "user_agent",
	TokenHash:     "token_hash",
	TokenSalt:     "token_salt",
	CreatedAt:     "created_at",
	LastSeenAt:    "last_seen_at",
	LastIP:        "last_ip",
	RevokedAt:     "revoked_at",
	CanWrite:      "can_write",
	CanAgentInput: "can_agent_input",
	ExpiresAt:     "expires_at",
}

// MobileTrustedNetwork names table mobile_trusted_network.
var MobileTrustedNetwork = struct {
	Table     string
	ID        string
	Subnet    string
	RouterIP  string
	RouterMac string
	Interface string
	TrustedAt string
}{
	Table:     "mobile_trusted_network",
	ID:        "id",
	Subnet:    "subnet",
	RouterIP:  "router_ip",
	RouterMac: "router_mac",
	Interface: "interface",
	TrustedAt: "trusted_at",
}

// OpLog names table op_log.
var OpLog = struct {
	Table            string
	ID               string
	StartedMs        string
	DurationMs       string
	Category         string
	Kind             string
	Status           string
	Module           string
	Trigger          string
	Source           string
	Subject          string
	RepoRoot         string
	RepoName         string
	TaskID           string
	ParentID         string
	ConnectionID     string
	TabID            string
	Path             string
	Rows             string
	StepsDropped     string
	Background       string
	RepeatCount      string
	CommandTruncated string
	Command          string
	Error            string
	StepsJSON        string
}{
	Table:            "op_log",
	ID:               "id",
	StartedMs:        "started_ms",
	DurationMs:       "duration_ms",
	Category:         "category",
	Kind:             "kind",
	Status:           "status",
	Module:           "module",
	Trigger:          "trigger_",
	Source:           "source",
	Subject:          "subject",
	RepoRoot:         "repo_root",
	RepoName:         "repo_name",
	TaskID:           "task_id",
	ParentID:         "parent_id",
	ConnectionID:     "connection_id",
	TabID:            "tab_id",
	Path:             "path",
	Rows:             "rows",
	StepsDropped:     "steps_dropped",
	Background:       "background",
	RepeatCount:      "repeat_count",
	CommandTruncated: "command_truncated",
	Command:          "command",
	Error:            "error",
	StepsJSON:        "steps_json",
}

// ProofRevisions names table proof_revisions.
var ProofRevisions = struct {
	Table     string
	SessionID string
	Rev       string
	State     string
	CreatedAt string
	ClosedAt  string
	DraftID   string
	Reason    string
	Name      string
	Summary   string
}{
	Table:     "proof_revisions",
	SessionID: "session_id",
	Rev:       "rev",
	State:     "state",
	CreatedAt: "created_at",
	ClosedAt:  "closed_at",
	DraftID:   "draft_id",
	Reason:    "reason",
	Name:      "name",
	Summary:   "summary",
}

// ProofSessions names table proof_sessions.
var ProofSessions = struct {
	Table      string
	ID         string
	State      string
	CurrentRev string
	PendingRev string
	CreatedAt  string
	ClosedAt   string
	UpdatedAt  string
	Name       string
	NameKey    string
	Summary    string
}{
	Table:      "proof_sessions",
	ID:         "id",
	State:      "state",
	CurrentRev: "current_rev",
	PendingRev: "pending_rev",
	CreatedAt:  "created_at",
	ClosedAt:   "closed_at",
	UpdatedAt:  "updated_at",
	Name:       "name",
	NameKey:    "name_key",
	Summary:    "summary",
}

// ProofSteps names table proof_steps.
var ProofSteps = struct {
	Table         string
	SessionID     string
	Rev           string
	Ordinal       string
	View          string
	Diff          string
	PayloadBytes  string
	OriginOrdinal string
	Description   string
	Query         string
	Language      string
	Source        string
	Payload       string
	StepKey       string
}{
	Table:         "proof_steps",
	SessionID:     "session_id",
	Rev:           "rev",
	Ordinal:       "ordinal",
	View:          "view",
	Diff:          "diff",
	PayloadBytes:  "payload_bytes",
	OriginOrdinal: "origin_ordinal",
	Description:   "description",
	Query:         "query",
	Language:      "language",
	Source:        "source",
	Payload:       "payload",
	StepKey:       "step_key",
}

// ProofTaskLinks names table proof_task_links.
var ProofTaskLinks = struct {
	Table         string
	SessionID     string
	TaskID        string
	Source        string
	LinkedAt      string
	KiraSessionID string
	StepID        string
	StepName      string
	Slug          string
}{
	Table:         "proof_task_links",
	SessionID:     "session_id",
	TaskID:        "task_id",
	Source:        "source",
	LinkedAt:      "linked_at",
	KiraSessionID: "kira_session_id",
	StepID:        "step_id",
	StepName:      "step_name",
	Slug:          "slug",
}

// ProofViewState names table proof_view_state.
var ProofViewState = struct {
	Table     string
	SessionID string
	Rev       string
	Ordinal   string
	UpdatedAt string
	State     string
}{
	Table:     "proof_view_state",
	SessionID: "session_id",
	Rev:       "rev",
	Ordinal:   "ordinal",
	UpdatedAt: "updated_at",
	State:     "state",
}

// RunnerGrants names table runner_grants.
var RunnerGrants = struct {
	Table     string
	SessionID string
	Kind      string
	TokenHash string
	Salt      string
	GrantJSON string
}{
	Table:     "runner_grants",
	SessionID: "session_id",
	Kind:      "kind",
	TokenHash: "token_hash",
	Salt:      "salt",
	GrantJSON: "grant_json",
}

// RunnerSessions names table runner_sessions.
var RunnerSessions = struct {
	Table     string
	SessionID string
	HostID    string
	RunnerVer string
	Kind      string
	Owner     string
	LastSeq   string
}{
	Table:     "runner_sessions",
	SessionID: "session_id",
	HostID:    "host_id",
	RunnerVer: "runner_ver",
	Kind:      "kind",
	Owner:     "owner",
	LastSeq:   "last_seq",
}

// ScriptCollections names table script_collections.
var ScriptCollections = struct {
	Table     string
	Name      string
	SortOrder string
}{
	Table:     "script_collections",
	Name:      "name",
	SortOrder: "sort_order",
}

// ScriptRunLogs names table script_run_logs.
var ScriptRunLogs = struct {
	Table  string
	RunID  string
	Seq    string
	Stream string
	Text   string
}{
	Table:  "script_run_logs",
	RunID:  "run_id",
	Seq:    "seq",
	Stream: "stream",
	Text:   "text",
}

// ScriptRuns names table script_runs.
var ScriptRuns = struct {
	Table          string
	ID             string
	TriggerKind    string
	State          string
	RestorePending string
	CreatedAt      string
	StartedAt      string
	FinishedAt     string
	ScriptID       string
	ScriptName     string
	Color          string
	Kind           string
	TerminalID     string
	Cwd            string
	Command        string
	Model          string
	SessionID      string
	TaskID         string
	TaskTitle      string
	BranchID       string
	BranchLabel    string
	ResumeID       string
	ResumedFrom    string
	Provider       string
	Prompt         string
	ParamsJSON     string
	ToolsJSON      string
	OutcomeJSON    string
	FinishJSON     string
}{
	Table:          "script_runs",
	ID:             "id",
	TriggerKind:    "trigger_kind",
	State:          "state",
	RestorePending: "restore_pending",
	CreatedAt:      "created_at",
	StartedAt:      "started_at",
	FinishedAt:     "finished_at",
	ScriptID:       "script_id",
	ScriptName:     "script_name",
	Color:          "color",
	Kind:           "kind",
	TerminalID:     "terminal_id",
	Cwd:            "cwd",
	Command:        "command",
	Model:          "model",
	SessionID:      "session_id",
	TaskID:         "task_id",
	TaskTitle:      "task_title",
	BranchID:       "branch_id",
	BranchLabel:    "branch_label",
	ResumeID:       "resume_id",
	ResumedFrom:    "resumed_from",
	Provider:       "provider",
	Prompt:         "prompt",
	ParamsJSON:     "params_json",
	ToolsJSON:      "tools_json",
	OutcomeJSON:    "outcome_json",
	FinishJSON:     "finish_json",
}

// Scripts names table scripts.
var Scripts = struct {
	Table            string
	ID               string
	Kind             string
	DirMode          string
	UseAdeDir        string
	SortOrder        string
	CreatedAt        string
	UpdatedAt        string
	Name             string
	Command          string
	WorkingDir       string
	Color            string
	Collection       string
	ScheduleTaskID   string
	ScheduleBranchID string
	ParamsJSON       string
	SmartJSON        string
	ScheduleJSON     string
	ConfigJSON       string
}{
	Table:            "scripts",
	ID:               "id",
	Kind:             "kind",
	DirMode:          "dir_mode",
	UseAdeDir:        "use_ade_dir",
	SortOrder:        "sort_order",
	CreatedAt:        "created_at",
	UpdatedAt:        "updated_at",
	Name:             "name",
	Command:          "command",
	WorkingDir:       "working_dir",
	Color:            "color",
	Collection:       "collection",
	ScheduleTaskID:   "schedule_task_id",
	ScheduleBranchID: "schedule_branch_id",
	ParamsJSON:       "params_json",
	SmartJSON:        "smart_json",
	ScheduleJSON:     "schedule_json",
	ConfigJSON:       "config_json",
}

// SecretValues names table secret_values.
var SecretValues = struct {
	Table     string
	Scope     string
	Owner     string
	Name      string
	Value     string
	UpdatedMs string
}{
	Table:     "secret_values",
	Scope:     "scope",
	Owner:     "owner",
	Name:      "name",
	Value:     "value",
	UpdatedMs: "updated_ms",
}

// Settings names table settings.
var Settings = struct {
	Table string
	Key   string
	Value string
}{
	Table: "settings",
	Key:   "key",
	Value: "value",
}

// Tabs names table tabs.
var Tabs = struct {
	Table        string
	ID           string
	WindowKey    string
	ConnectionID string
	SortOrder    string
	Active       string
	Kind         string
	Path         string
	WorkspaceID  string
	StateJSON    string
}{
	Table:        "tabs",
	ID:           "id",
	WindowKey:    "window_key",
	ConnectionID: "connection_id",
	SortOrder:    "sort_order",
	Active:       "active",
	Kind:         "kind",
	Path:         "path",
	WorkspaceID:  "workspace_id",
	StateJSON:    "state_json",
}

// TaskFileIntents names table task_file_intents.
var TaskFileIntents = struct {
	Table     string
	TaskID    string
	RelPath   string
	Sha256    string
	Writer    string
	CreatedAt string
}{
	Table:     "task_file_intents",
	TaskID:    "task_id",
	RelPath:   "rel_path",
	Sha256:    "sha256",
	Writer:    "writer",
	CreatedAt: "created_at",
}

// TaskFiles names table task_files.
var TaskFiles = struct {
	Table          string
	TaskID         string
	RelPath        string
	Kind           string
	Size           string
	Version        string
	Sha256         string
	AcceptedSha256 string
	AcceptedBy     string
	AcceptedAt     string
	Review         string
	Problem        string
}{
	Table:          "task_files",
	TaskID:         "task_id",
	RelPath:        "rel_path",
	Kind:           "kind",
	Size:           "size",
	Version:        "version",
	Sha256:         "sha256",
	AcceptedSha256: "accepted_sha256",
	AcceptedBy:     "accepted_by",
	AcceptedAt:     "accepted_at",
	Review:         "review",
	Problem:        "problem",
}

// UiLayout names table ui_layout.
var UiLayout = struct {
	Table string
	Key   string
	Value string
}{
	Table: "ui_layout",
	Key:   "key",
	Value: "value",
}

// Windows names table windows.
var Windows = struct {
	Table      string
	Key        string
	SortOrder  string
	Mode       string
	BoundsJSON string
}{
	Table:      "windows",
	Key:        "key",
	SortOrder:  "sort_order",
	Mode:       "mode",
	BoundsJSON: "bounds_json",
}
