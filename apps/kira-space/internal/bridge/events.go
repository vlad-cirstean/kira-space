package bridge

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/metrics"
)

// ChannelCodeSearch carries coalesced search file groups, sent with EmitTo (one window).
const ChannelCodeSearch = appevent.ChannelCodeSearch

// ChannelMobilePairing, ChannelMobileDevices and ChannelMobileStatus are desktop-only, off the
// mobileweb event allowlist.
const (
	ChannelMobilePairing = "kira:mobile:pairing"
	ChannelMobileDevices = "kira:mobile:devices"
	ChannelMobileStatus  = "kira:mobile:status"
	// ChannelMobileOpenLaunch asks one window (EmitTo) to open a phone-started launch's terminal;
	// ChannelMobileTerminals pushes the held terminals.
	ChannelMobileOpenLaunch = "kira:mobile:openLaunch"
	ChannelMobileTerminals  = "kira:mobile:terminals"
)

// ChannelHostsChanged carries the whole Docker host list after any record or state change.
const ChannelHostsChanged = "kira:hosts:changed"

const ChannelCustomScriptsChanged = "kira:customScripts:changed"

// ChannelGitCredential broadcasts the credential relay snapshot: every pending prompt.
const ChannelGitCredential = "kira:git:credential"

// ChannelSettingsChanged and ChannelLayoutChanged broadcast SettingsService.Set and
// LayoutService.Set.
const (
	ChannelSettingsChanged = appevent.ChannelSettingsChanged
	ChannelLayoutChanged   = appevent.ChannelLayoutChanged
)

// ChannelFlushBeforeClose and ChannelWindowFlushBeforeClose trigger the quit-wide and per-window
// flush handshakes.
const (
	ChannelFlushBeforeClose       = appevent.ChannelFlushBeforeClose
	ChannelWindowFlushBeforeClose = appevent.ChannelWindowFlushBeforeClose
)

// ChannelTabsInbound nudges one window (EmitTo) to pull moved tabs; ChannelWindowsChanged
// broadcasts a changed live window set.
const (
	ChannelTabsInbound    = "kira:tabs:inbound"
	ChannelWindowsChanged = "kira:windows:changed"
)

// RevealTerminalEvent, RevealTaskEvent and RevealScriptRunEvent are the payloads of the three
// reveal channels; PromptRevealEvent of the prompts one.
type (
	RevealTerminalEvent struct {
		TerminalID string `json:"terminalId"`
	}
	RevealTaskEvent struct {
		TaskID string `json:"taskId"`
	}
	RevealScriptRunEvent struct {
		RunID string `json:"runId"`
		Label string `json:"label"`
	}
	PromptRevealEvent struct {
		ID string `json:"id"`
	}
	// LlmPromptsChangedEvent carries the store revision after a change.
	LlmPromptsChangedEvent struct {
		Revision uint64 `json:"revision"`
	}
	// ConnectionConfigChangedEvent is an empty object: a window re-fetches the configs.
	ConnectionConfigChangedEvent struct{}
)

// ChannelTerminal is the embedded terminal's push channel, EmitTo'd to its window.
const ChannelTerminal = appevent.ChannelTerminal

const (
	ChannelAgentSessions = appevent.ChannelAgentSessions
	ChannelAgentEvent    = appevent.ChannelAgentEvent
)

// ChannelAgentRevealTerminal and ChannelAgentRevealTask are notification-click pushes (EmitTo):
// show that terminal tab or ADE task; not on the phone allowlist.
const (
	ChannelAgentRevealTerminal = "kira:agent:revealTerminal"
	ChannelAgentRevealTask     = "kira:agent:revealTask"
	// ChannelAgentRevealScriptRun opens a script run's tab; payload {runId, label}.
	ChannelAgentRevealScriptRun = "kira:agent:revealScriptRun"
)

// The five below are the window-chrome channels from internal/appevent.
const (
	ChannelOpenSettings       = appevent.ChannelOpenSettings
	ChannelCheckForUpdates    = appevent.ChannelCheckForUpdates
	ChannelToggleProjectPanel = appevent.ChannelToggleProjectPanel
	ChannelTabNext            = appevent.ChannelTabNext
	ChannelTabPrev            = appevent.ChannelTabPrev
	ChannelTabClose           = appevent.ChannelTabClose
	ChannelKeepAwake          = appevent.ChannelKeepAwake
	ChannelAppMetrics         = appevent.ChannelAppMetrics
	ChannelCommandPalette     = "kira:menu:commandPalette"
	ChannelViewFind           = "kira:menu:viewFind"
	// ChannelReviewCode is the Review Code menu item: opens the review for the focused task or
	// branch.
	ChannelReviewCode = "kira:menu:reviewCode"
	// The four below are module actions with one chord each; the renderer picks the effect by
	// active module.
	ChannelNew             = "kira:menu:new"
	ChannelNewAlternate    = "kira:menu:newAlternate"
	ChannelImport          = "kira:menu:import"
	ChannelApiEnvironments = "kira:menu:apiEnvironments"
)

const (
	ChannelToggleOperationsPanel = appevent.ChannelToggleOperationsPanel
	ChannelOpUpdate              = appevent.ChannelOpUpdate
	ChannelOpBatch               = appevent.ChannelOpBatch
)

// Events is the push wrapper every emitting bridge service uses.
type Events struct {
	*appevent.Events
	emit appevent.Emitter
}

func NewEvents(e appevent.Emitter) *Events {
	return &Events{Events: appevent.NewEvents(e), emit: e}
}

func (ev *Events) AttachMetrics(m *metrics.Ticker) (detach func()) {
	return m.OnSample(func(sample metrics.Sample) {
		ev.emit.Emit(ChannelAppMetrics, sample)
	})
}

// AttachOpLog broadcasts every op record change to all windows; background changes arrive coalesced
// on ChannelOpBatch.
func (ev *Events) AttachOpLog(l *oplog.Log) (detach func()) {
	d1 := l.OnUpdate(func(r oplog.Record) {
		ev.emit.Emit(ChannelOpUpdate, r)
	})
	d2 := l.OnBatch(func(rs []oplog.Record) {
		ev.emit.Emit(ChannelOpBatch, rs)
	})
	return func() { d1(); d2() }
}

const ChannelApprovalsChanged = appevent.ChannelApprovalsChanged

func (ev *Events) AttachApprovals(q *approvals.Queue) (detach func()) {
	return q.OnChange(func(list []approvals.Item) { ev.emit.Emit(ChannelApprovalsChanged, list) })
}

// GitEventPrefix prefixes every git event name pushed to one window with EmitTo.
const GitEventPrefix = "kira:git:"
