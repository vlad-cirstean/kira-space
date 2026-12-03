// Each app's internal/bridge/events.go owns its channel constants and Attach; this package is the
// shared core they embed.
package appevent

// Emitter is the Go-to-renderer push seam: internal/shell implements it over Event.Emit and
// DispatchWailsEvent, so no bridge file imports Wails.
type Emitter interface {
	Emit(name string, data any)
	EmitTo(windowKey string, name string, data any)
	EmitFocused(name string, data any)
}

// Events is both apps' shared bridge core: the signal and broadcast primitives every push producer
// needs, nothing app-specific.
type Events struct {
	emit Emitter
}

func NewEvents(e Emitter) *Events {
	return &Events{emit: e}
}

// Signal emits a payload-free channel (nil, not {}) to the focused window only, as Electron's
// sendToFocusedWindow.
func (ev *Events) Signal(channel string) {
	ev.emit.EmitFocused(channel, nil)
}

// SignalTo is Signal aimed by key rather than focus: the per-window close-flush trigger.
func (ev *Events) SignalTo(windowKey, channel string) {
	ev.emit.EmitTo(windowKey, channel, nil)
}

// Broadcast emits a payload-free channel to every window, the quit handshake's trigger: every
// window must flush, so it skips Signal's focused-only delivery.
func (ev *Events) Broadcast(channel string) {
	ev.emit.Emit(channel, nil)
}

// These channels are byte-identical in both apps: the menu, quit, close-flush and window-chrome
// wire vocabulary.
const (
	ChannelFlushBeforeClose       = "kira:app:flushBeforeClose"
	ChannelWindowFlushBeforeClose = "kira:window:flushBeforeClose"
	ChannelSettingsChanged        = "kira:settings:changed"
	ChannelLayoutChanged          = "kira:layout:changed"
	ChannelTerminal               = "kira:terminal:data"
	ChannelCodeSearch             = "kira:code:search"
	// The seven below are Studio's native-menu and window-chrome channels that Kira Space now wires
	// too, byte-identical on both sides.
	ChannelOpenSettings = "kira:menu:openSettings"
	// App menu > Check for Updates…, shared via shell.AppMenuHead.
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
	ChannelAgentSessions = "kira:agent:sessions"
	ChannelAgentEvent    = "kira:agent:event"
	// ChannelScriptRunsChanged pushes one changed script run to every window.
	ChannelScriptRunsChanged = "kira:scriptRuns:changed"
	// Space's op log dock shares Studio's toggle channel and update push.
	ChannelToggleOperationsPanel = "kira:menu:toggleOperationsPanel"
	ChannelOpUpdate              = "kira:op:update"
	ChannelOpBatch               = "kira:op:batch"
	// the routed popup list (broadcast) and a reveal for one window.
	ChannelPromptsChanged = "kira:prompts:changed"
	ChannelPromptsReveal  = "kira:prompts:reveal"
	// ChannelApprovalsChanged broadcasts the full pending approvals list (internal/approvals).
	ChannelApprovalsChanged = "kira:approvals:changed"
	// ChannelLlmPromptsChanged broadcasts {revision} after the prompt overrides file changed.
	ChannelLlmPromptsChanged = "kira:llmPrompts:changed"
)
