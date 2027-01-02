package model

import (
	"encoding/json"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/appsettings"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/appstorage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/execrules"
)

type CodeRepo struct {
	ID        string `json:"id"`
	Name      string `json:"name"`
	Root      string `json:"root"`
	RepoID    string `json:"repoId"`
	SortOrder int    `json:"sortOrder"`
	Color     string `json:"color"`
	CreatedAt string `json:"createdAt"`
	Hidden    bool   `json:"hidden"`
}

type DataSettings struct {
	DefaultPageSize int `json:"defaultPageSize"`
}

type CacheSettings struct {
	L2BudgetMb int `json:"l2BudgetMb"`
}

type DbMcpSettings struct {
	ServerEnabled        bool                             `json:"serverEnabled"`
	PreviewResponses     bool                             `json:"previewResponses"`
	FocusOnApproval      bool                             `json:"focusOnApproval"`
	ExecRules            []execrules.Rule                 `json:"execRules"`
	ExecDefaults         map[string]execcmd.Levels        `json:"execDefaults"`
	ExecReview           map[string]execcmd.ReviewClasses `json:"execReview"`
	ExecRulesInvalid     bool                             `json:"execRulesInvalid"`
	KeptRetentionMinutes int                              `json:"keptRetentionMinutes"`
	ExecTool             bool                             `json:"execTool"`
	ExecUnknown          string                           `json:"execUnknown"`
}

type ApiSettings struct {
	HTTPVersion      string `json:"httpVersion"`
	RequestTimeoutMs int    `json:"requestTimeoutMs"`
	MaxResponseMb    int    `json:"maxResponseMb"`
	SSLVerify        bool   `json:"sslVerify"`
	FollowRedirects  bool   `json:"followRedirects"`
	MaxRedirects     int    `json:"maxRedirects"`
	DisableCookieJar bool   `json:"disableCookieJar"`
}

type DataPatch struct {
	DefaultPageSize *int `json:"defaultPageSize,omitempty"`
}

type CachePatch struct {
	L2BudgetMb *int `json:"l2BudgetMb,omitempty"`
}

type ApiPatch struct {
	HTTPVersion      *string `json:"httpVersion,omitempty"`
	RequestTimeoutMs *int    `json:"requestTimeoutMs,omitempty"`
	MaxResponseMb    *int    `json:"maxResponseMb,omitempty"`
	SSLVerify        *bool   `json:"sslVerify,omitempty"`
	FollowRedirects  *bool   `json:"followRedirects,omitempty"`
	MaxRedirects     *int    `json:"maxRedirects,omitempty"`
	DisableCookieJar *bool   `json:"disableCookieJar,omitempty"`
}

type DbMcpPatch struct {
	ServerEnabled        *bool                             `json:"serverEnabled,omitempty"`
	PreviewResponses     *bool                             `json:"previewResponses,omitempty"`
	FocusOnApproval      *bool                             `json:"focusOnApproval,omitempty"`
	ExecRules            *[]execrules.Rule                 `json:"execRules,omitempty"`
	ExecDefaults         *map[string]execcmd.Levels        `json:"execDefaults,omitempty"`
	ExecReview           *map[string]execcmd.ReviewClasses `json:"execReview,omitempty"`
	KeptRetentionMinutes *int                              `json:"keptRetentionMinutes,omitempty"`
	ExecTool             *bool                             `json:"execTool,omitempty"`
	ExecUnknown          *string                           `json:"execUnknown,omitempty"`
}

type PanelProject struct {
	Visible bool `json:"visible"`
}

type PanelAde struct {
	Width     float64 `json:"width"`
	SideOpen  bool    `json:"sideOpen"`
	SideWidth float64 `json:"sideWidth"`
}

type PanelCellEditor struct {
	Height float64 `json:"height"`
}

type PanelSizes struct {
	Project    ProjectSize    `json:"project"`
	Operations OperationsSize `json:"operations"`
}

type ProjectSize struct {
	Width        float64 `json:"width"`
	WidthUserSet bool    `json:"widthUserSet"`
}

type OperationsSize struct {
	Height float64 `json:"height"`
}

type Layout struct {
	Panel struct {
		Project    PanelProject    `json:"project"`
		Ade        PanelAde        `json:"ade"`
		CellEditor PanelCellEditor `json:"cellEditor"`
	} `json:"panel"`
	Modes map[string]PanelSizes `json:"modes"`
}

type PanelProjectPatch struct {
	Visible *bool `json:"visible,omitempty"`
}

type ProjectSizePatch struct {
	Width        *float64 `json:"width,omitempty"`
	WidthUserSet *bool    `json:"widthUserSet,omitempty"`
}

type OperationsSizePatch struct {
	Height *float64 `json:"height,omitempty"`
}

type PanelSizesPatch struct {
	Project    *ProjectSizePatch    `json:"project,omitempty"`
	Operations *OperationsSizePatch `json:"operations,omitempty"`
}

type PanelAdePatch struct {
	Width     *float64 `json:"width,omitempty"`
	SideOpen  *bool    `json:"sideOpen,omitempty"`
	SideWidth *float64 `json:"sideWidth,omitempty"`
}

type PanelCellEditorPatch struct {
	Height *float64 `json:"height,omitempty"`
}

type PanelsPatch struct {
	Project    *PanelProjectPatch    `json:"project,omitempty"`
	Ade        *PanelAdePatch        `json:"ade,omitempty"`
	CellEditor *PanelCellEditorPatch `json:"cellEditor,omitempty"`
}

type LayoutPatch struct {
	Panel *PanelsPatch               `json:"panel,omitempty"`
	Modes map[string]PanelSizesPatch `json:"modes,omitempty"`
}

type MobileDevice struct {
	ID            string `json:"id"`
	Label         string `json:"label"`
	UserAgent     string `json:"userAgent"`
	CreatedAt     int64  `json:"createdAt"`
	LastSeenAt    int64  `json:"lastSeenAt"`
	LastIP        string `json:"lastIp"`
	RevokedAt     *int64 `json:"revokedAt"`
	ExpiresAt     int64  `json:"expiresAt"`
	CanWrite      bool   `json:"canWrite"`
	CanAgentInput bool   `json:"canAgentInput"`
}

type AdvancedSettings struct {
	GitLogLevel        string `json:"gitLogLevel"`
	NotifyPrompts      bool   `json:"notifyPrompts"`
	OpLogRetentionDays int    `json:"opLogRetentionDays"`
	ExpensiveQueryRows int    `json:"expensiveQueryRows"`
}

type Appearance struct {
	appsettings.Appearance
	InlineBlame bool   `json:"inlineBlame"`
	DateFormat  string `json:"dateFormat"`
}

type GitSettings struct {
	ProtectedBranches        []string `json:"protectedBranches"`
	FetchAutoIntervalMinutes int      `json:"fetchAutoIntervalMinutes"`
	GitPath                  string   `json:"gitPath"`
	GraphFontSize            int      `json:"graphFontSize"`
}

type AdeSettings struct {
	HistoryDays            int      `json:"historyDays"`
	OffDays                []string `json:"offDays"`
	WorkWeekendDays        []string `json:"workWeekendDays"`
	WorkdayHours           float64  `json:"workdayHours"`
	SpanDayShare           float64  `json:"spanDayShare"`
	HeadlessSettingSources string   `json:"headlessSettingSources"`
}

type AgentSettings struct {
	appsettings.Agent
	KeepAwakeWithAgents  bool `json:"keepAwakeWithAgents"`
	NotifyEnabled        bool `json:"notifyEnabled"`
	NotifyOnFinished     bool `json:"notifyOnFinished"`
	NotifyOnNeedsInput   bool `json:"notifyOnNeedsInput"`
	NotifyOnRunEnded     bool `json:"notifyOnRunEnded"`
	NotifyIncludeMessage bool `json:"notifyIncludeMessage"`
	UsageEnabled         bool `json:"usageEnabled"`
	StopGate             bool `json:"stopGate"`
	ConfirmTaskCreate    bool `json:"confirmTaskCreate"`
	StepAgentsSpawn      bool `json:"stepAgentsSpawn"`
}

type MobileSettings struct {
	Enabled    bool `json:"enabled"`
	Port       int  `json:"port"`
	AgentInput bool `json:"agentInput"`
}

type CaptureSettings struct {
	Enabled bool   `json:"enabled"`
	Hotkey  string `json:"hotkey"`
}

type Settings struct {
	Appearance Appearance       `json:"appearance"`
	Advanced   AdvancedSettings `json:"advanced"`
	Git        GitSettings      `json:"git"`
	Ade        AdeSettings      `json:"ade"`
	Mobile     MobileSettings   `json:"mobile"`
	Capture    CaptureSettings  `json:"capture"`
	Agent      AgentSettings    `json:"agent"`
	Data       DataSettings     `json:"data"`
	Cache      CacheSettings    `json:"cache"`
	Api        ApiSettings      `json:"api"`
	DbMcp      DbMcpSettings    `json:"dbMcp"`
}

type AdvancedPatch struct {
	GitLogLevel        *string `json:"gitLogLevel,omitempty"`
	NotifyPrompts      *bool   `json:"notifyPrompts,omitempty"`
	OpLogRetentionDays *int    `json:"opLogRetentionDays,omitempty"`
	ExpensiveQueryRows *int    `json:"expensiveQueryRows,omitempty"`
}

type AppearancePatch struct {
	appsettings.AppearancePatch
	InlineBlame *bool   `json:"inlineBlame,omitempty"`
	DateFormat  *string `json:"dateFormat,omitempty"`
}

type GitPatch struct {
	ProtectedBranches        *[]string `json:"protectedBranches,omitempty"`
	FetchAutoIntervalMinutes *int      `json:"fetchAutoIntervalMinutes,omitempty"`
	GitPath                  *string   `json:"gitPath,omitempty"`
	GraphFontSize            *int      `json:"graphFontSize,omitempty"`
}

type AdePatch struct {
	HistoryDays            *int      `json:"historyDays,omitempty"`
	OffDays                *[]string `json:"offDays,omitempty"`
	WorkWeekendDays        *[]string `json:"workWeekendDays,omitempty"`
	WorkdayHours           *float64  `json:"workdayHours,omitempty"`
	SpanDayShare           *float64  `json:"spanDayShare,omitempty"`
	HeadlessSettingSources *string   `json:"headlessSettingSources,omitempty"`
}

type AgentPatch struct {
	appsettings.AgentPatch
	KeepAwakeWithAgents  *bool `json:"keepAwakeWithAgents,omitempty"`
	NotifyEnabled        *bool `json:"notifyEnabled,omitempty"`
	NotifyOnFinished     *bool `json:"notifyOnFinished,omitempty"`
	NotifyOnNeedsInput   *bool `json:"notifyOnNeedsInput,omitempty"`
	NotifyOnRunEnded     *bool `json:"notifyOnRunEnded,omitempty"`
	NotifyIncludeMessage *bool `json:"notifyIncludeMessage,omitempty"`
	UsageEnabled         *bool `json:"usageEnabled,omitempty"`
	StopGate             *bool `json:"stopGate,omitempty"`
	ConfirmTaskCreate    *bool `json:"confirmTaskCreate,omitempty"`
	StepAgentsSpawn      *bool `json:"stepAgentsSpawn,omitempty"`
}

type MobilePatch struct {
	Enabled    *bool `json:"enabled,omitempty"`
	Port       *int  `json:"port,omitempty"`
	AgentInput *bool `json:"agentInput,omitempty"`
}

type CapturePatch struct {
	Enabled *bool   `json:"enabled,omitempty"`
	Hotkey  *string `json:"hotkey,omitempty"`
}

type SettingsPatch struct {
	Appearance *AppearancePatch `json:"appearance,omitempty"`
	Advanced   *AdvancedPatch   `json:"advanced,omitempty"`
	Git        *GitPatch        `json:"git,omitempty"`
	Ade        *AdePatch        `json:"ade,omitempty"`
	Mobile     *MobilePatch     `json:"mobile,omitempty"`
	Capture    *CapturePatch    `json:"capture,omitempty"`
	Agent      *AgentPatch      `json:"agent,omitempty"`
	Data       *DataPatch       `json:"data,omitempty"`
	Cache      *CachePatch      `json:"cache,omitempty"`
	Api        *ApiPatch        `json:"api,omitempty"`
	DbMcp      *DbMcpPatch      `json:"dbMcp,omitempty"`
}

type TabRecord struct {
	ID           string          `json:"id"`
	ConnectionID *string         `json:"connectionId,omitempty"`
	Path         string          `json:"path"`
	Kind         string          `json:"kind"`
	State        json.RawMessage `json:"state"`
	Order        int             `json:"order"`
	Active       bool            `json:"active"`
	WorkspaceID  *string         `json:"workspaceId"`
}

type WindowBounds = appstorage.WindowBounds

type WindowRecord = appstorage.WindowRecord

const AdeArtifactChangeRequest = "changeRequest"
const AdeArtifactIssue = "issue"
const AdeArtifactBranch = "branch"
const AdeArtifactDeployment = "deployment"
const AdeArtifactDoc = "doc"
const AdeArtifactLink = "link"
const AdeArtifactSourceAgent = "agent"
const AdeArtifactSourceUser = "user"
const AdeHandoverSourceAgent = "agent"
const AdeHandoverSourceUser = "user"
const AdeHandoverSourceOrchestrator = "orchestrator"
const AdeHandoverSourcePass = "pass"
const AdeHandoverSourceChild = "child"
const AdeHandoverDraft = "draft"
const AdeHandoverHanded = "handed"
const AdeHandoverNote = "note"
const AdeSessionStateRunning = "running"
const AdeSessionStateStopped = "stopped"
const AdeSessionModeTUI = "tui"
const AdeTaskKindTask = "task"
const AdeTaskKindReview = "review"
const AdeTaskKindParked = "parked"
const AdeSetupRunning = "running"
const AdeSetupReady = "ready"
const AdeSetupFailed = "failed"
const AdeBranchOriginAgent = "agent"
const AdeBranchKindMine = "mine"
const AdeBranchKindReview = "review"
const AdeBranchKindParked = "parked"
const AdeEventStepsSet = "steps.set"
const AdeEventStepEnter = "step.enter"
const AdeEventStepGoto = "step.goto"
const AdeEventStepFinish = "step.finish"
const AdeEventWorkflowPick = "workflow.pick"
const AdeEventStatusSet = "status.set"
const AdeEventMessage = "message"
const AdeEventStopReminder = "stop.reminder"
const AdeEventAutoAccept = "auto.accept"
const AdeEventKindChange = "kind.change"
const AdeEventPush = "push"
const AdeEventSessionStart = "session.start"
const AdeEventSessionEnd = "session.end"
const AdeEventSessionFinished = "session.finished"
const AdeEventSessionInput = "session.input"
const AdeEventSessionCompact = "session.compact"
const AdeEventReminderSent = "reminder.sent"
const AdeEventPROpen = "pr.open"
const AdeEventPRMerge = "pr.merge"
const AdeEventPRChange = "pr.change"
const AdeEventCIChange = "ci.change"
const AdeEventSandboxDenied = "sandbox.denied"
const AdeEventSandboxSet = "sandbox.set"
const AdeEventSandboxAck = "sandbox.ack"
const AdeOutcomeDone = "done"
const AdeOutcomeFailed = "failed"
const AdeOutcomeSkipped = "skipped"
const AdeActorOrchestrator = "orchestrator"
const AdeActorStep = "step"
const AdeActorUser = "user"
const AdeActorKira = "kira"
const GitHostSchemaVersion = 4
const DefaultPrepareTimeout = "15m"
const GraphPageSizeMin = 100
const GraphPageSizeMax = 50000
const MaxScriptRefName = 200
const DefaultCaptureHotkey = "CmdOrCtrl+Shift+K"
const AutomationsWorkspaceID = "automations"
const TaskFileAccepted = "accepted"
const TaskFilePending = "pending"
const TaskFileInvalid = "invalid"
