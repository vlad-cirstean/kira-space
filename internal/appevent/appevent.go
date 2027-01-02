// Package appevent holds the push seam between a producer and its host, and the shared channels.
package appevent

// Emitter is the Go-to-renderer push seam: the host implements it, so
// no bridge file imports one.
type Emitter interface {
	Emit(name string, data any)
	EmitTo(windowKey string, name string, data any)
	EmitFocused(name string, data any)
}

// These channels are byte-identical in both apps: the menu, quit, close-flush and window-chrome
// wire vocabulary.
const (
	ChannelFlushBeforeClose       = "kira:app:flushBeforeClose"
	ChannelWindowFlushBeforeClose = "kira:window:flushBeforeClose"
	ChannelWindowCloseHeld        = "kira:window:closeHeld"
	ChannelSettingsChanged        = "kira:settings:changed"
	ChannelLayoutChanged          = "kira:layout:changed"
	ChannelTerminal               = "kira:terminal:data"
	ChannelCodeSearch             = "kira:code:search"
	// The seven below are Studio's native-menu and window-chrome channels that Kira Space now wires
	// too, byte-identical on both sides.
	ChannelOpenSettings       = "kira:menu:openSettings"
	ChannelCheckForUpdates    = "kira:menu:checkForUpdates"
	ChannelToggleProjectPanel = "kira:menu:toggleProjectPanel"
	ChannelTabNext            = "kira:menu:tabNext"
	ChannelTabPrev            = "kira:menu:tabPrev"
	ChannelTabClose           = "kira:menu:tabClose"
	ChannelKeepAwake          = "kira:keepAwake:changed"
	ChannelAppMetrics         = "kira:app:metrics"
	// ChannelAgentSessions and ChannelAgentEvent are agent-activity monitoring's wire channels; no
	// app wires either (CHANNEL.agentSessions and agentEvent in packages/shared/protocol/events.ts
	// mirror them).
	ChannelAgentSessions     = "kira:agent:sessions"
	ChannelAgentEvent        = "kira:agent:event"
	ChannelScriptRunsChanged = "kira:scriptRuns:changed"
	// Space's op log dock shares Studio's toggle channel and update push.
	ChannelToggleOperationsPanel = "kira:menu:toggleOperationsPanel"
	ChannelOpUpdate              = "kira:op:update"
	ChannelOpBatch               = "kira:op:batch"
	// the routed popup list (broadcast) and a reveal for one window.
	ChannelPromptsChanged    = "kira:prompts:changed"
	ChannelPromptsReveal     = "kira:prompts:reveal"
	ChannelApprovalsChanged  = "kira:approvals:changed"
	ChannelLlmPromptsChanged = "kira:llmPrompts:changed"
)
