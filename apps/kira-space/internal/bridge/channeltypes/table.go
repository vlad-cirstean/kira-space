// Package channeltypes is the table of every push channel with its payload type. genwire writes
// the Rust channel constants from it, and the flow harness checks each emit against it.
package channeltypes

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentusage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/configsync"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mobileterm"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/openedfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/proof"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/docker"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/metrics"
	"github.com/kirathecat/kira-studio/internal/prompts"
	"github.com/kirathecat/kira-studio/internal/scriptruns"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/terminal"
)

// Row is one channel. Payload is a zero value of the emitted type; nil means no payload.
type Row struct {
	Name    string
	Payload any
}

func git(event string, payload any) Row {
	return Row{bridge.GitEventPrefix + event, payload}
}

// Rows lists every channel once.
var Rows = []Row{
	{appevent.ChannelFlushBeforeClose, nil},
	{appevent.ChannelWindowFlushBeforeClose, nil},
	{appevent.ChannelWindowCloseHeld, nil},
	{bridge.ChannelSettingsChanged, model.Settings{}},
	{bridge.ChannelLayoutChanged, model.Layout{}},
	{bridge.ChannelTerminal, terminal.Event{}},
	{bridge.ChannelCodeSearch, bridge.CodeSearchEvent{}},

	{bridge.ChannelOpenSettings, nil},
	{bridge.ChannelCheckForUpdates, nil},
	{bridge.ChannelToggleProjectPanel, nil},
	{bridge.ChannelToggleOperationsPanel, nil},
	{bridge.ChannelTabNext, nil},
	{bridge.ChannelTabPrev, nil},
	{bridge.ChannelTabClose, nil},
	{bridge.ChannelCommandPalette, nil},
	{bridge.ChannelViewFind, nil},
	{bridge.ChannelReviewCode, nil},
	{bridge.ChannelNew, nil},
	{bridge.ChannelNewAlternate, nil},
	{bridge.ChannelImport, nil},
	{bridge.ChannelApiEnvironments, nil},
	{bridge.ChannelNewConnection, nil},
	{bridge.ChannelNewRequest, nil},
	{bridge.ChannelImportPostman, nil},
	{bridge.ChannelImportDataGrip, nil},
	{bridge.ChannelViewRefresh, nil},
	{bridge.ChannelViewRun, nil},
	{bridge.ChannelViewRunAll, nil},
	{bridge.ChannelViewFormat, nil},

	{bridge.ChannelKeepAwake, bridge.KeepAwakeStatus{}},
	{bridge.ChannelAppMetrics, metrics.Sample{}},
	{appevent.ChannelScriptRunsChanged, scriptruns.Run{}},
	{bridge.ChannelScriptRunLog, scriptruns.LogPush{}},
	{bridge.ChannelOpUpdate, oplog.Record{}},
	{bridge.ChannelOpBatch, []oplog.Record(nil)},
	{appevent.ChannelPromptsChanged, []prompts.Routed(nil)},
	{bridge.ChannelPromptsReveal, bridge.PromptRevealEvent{}},
	{bridge.ChannelApprovalsChanged, []approvals.Item(nil)},
	{appevent.ChannelLlmPromptsChanged, bridge.LlmPromptsChangedEvent{}},

	{appevent.ChannelAgentSessions, bridge.AgentSessionsEvent{}},
	{appevent.ChannelAgentEvent, harness.AgentEvent{}},
	{bridge.ChannelAgentRevealTerminal, bridge.RevealTerminalEvent{}},
	{bridge.ChannelAgentRevealTask, bridge.RevealTaskEvent{}},
	{bridge.ChannelAgentRevealScriptRun, bridge.RevealScriptRunEvent{}},
	{bridge.ChannelAgentContextChanged, nil},
	{bridge.ChannelAgentSettingsChanged, nil},
	{bridge.ChannelAgentUsage, agentusage.Snapshot{}},

	{bridge.ChannelMobilePairing, bridge.MobilePairingSnapshot{}},
	{bridge.ChannelMobileDevices, []model.MobileDevice(nil)},
	{bridge.ChannelMobileStatus, bridge.MobileStatus{}},
	{bridge.ChannelMobileOpenLaunch, bridge.WindowOpenLaunchEvent{}},
	{bridge.ChannelMobileTerminals, []mobileterm.Hold(nil)},

	{bridge.ChannelHostsChanged, []bridge.HostView(nil)},
	{bridge.ChannelCustomScriptsChanged, scripts.Snapshot{}},
	{bridge.ChannelGitCredential, []bridge.GitCredentialPrompt(nil)},
	{bridge.ChannelTabsInbound, nil},
	{bridge.ChannelWindowsChanged, nil},
	{bridge.ChannelRepoConfigChanged, nil},
	{bridge.ChannelConfigSyncChanged, configsync.Status{}},
	{bridge.ChannelCaptureItem, bridge.CaptureItem{}},
	{bridge.ChannelCaptureStatus, shell.HotkeyState{}},
	{bridge.ChannelKeptChanged, bridge.KeptChanged{}},
	{openedfiles.ChannelArrived, nil},
	{proof.ChannelChanged, proof.Changed{}},

	{bridge.ChannelConnectionState, model.ConnectionState{}},
	{bridge.ChannelMetadataInvalidated, ""},
	{bridge.ChannelConnectionsChanged, []model.ConnectionSummary(nil)},
	{bridge.ChannelConnectionConfigChanged, bridge.ConnectionConfigChangedEvent{}},
	{bridge.ChannelConnectionFiltersChanged, bridge.ConnectionFiltersChangedEvent{}},
	{bridge.ChannelSchemaChanged, model.ConnectionDDL{}},
	{bridge.ChannelGrpcCall, bridge.GrpcCallEvent{}},
	{bridge.ChannelMaskRulesChanged, bridge.MaskRulesChangedEvent{}},
	{bridge.ChannelApiDataChanged, bridge.ApiDataChanged{}},
	{bridge.ChannelEnvironmentsChanged, bridge.ApiDataChanged{}},
	{bridge.ChannelSavedQueriesChanged, bridge.SavedQueriesChangedEvent{}},
	{bridge.ChannelFilterHistoryChanged, bridge.FilterHistoryChangedEvent{}},
	{bridge.ChannelEngineState, nil},

	{adewire.ChannelBoard, adewire.BoardChangedEvent{}},
	{adewire.ChannelWorkflows, nil},
	{adewire.ChannelRepos, nil},
	{adewire.ChannelLog, adewire.LogEvent{}},
	{adewire.ChannelSessions, nil},
	{adewire.ChannelOpenSession, adewire.OpenSessionEvent{}},
	{adewire.ChannelFilesOpen, adewire.FileOpen{}},
	{adewire.ChannelReviewAgent, nil},
	{adewire.ChannelReview, adewire.ReviewEvent{}},
	{adewire.ChannelDbAudit, adewire.DbAuditEvent{}},

	{docker.ChannelChanged, docker.ChangedEvent{}},
	{docker.ChannelStatus, docker.Status{}},
	{docker.ChannelStats, docker.StatsEvent{}},
	{docker.ChannelLogs, docker.LogsEvent{}},
	{docker.ChannelExec, terminal.Event{}},
	{docker.ChannelRestore, docker.RestoreState{}},

	git("repo.changed", gitsession.Event{}),
	git("autoFetch.changed", gitsession.AutoFetchEvent{}),
	git("remote.progress", gitsession.RemoteProgress{}),
	git("repoSettings.changed", gitrpc.RepoSettingsChangedPayload{}),
}
