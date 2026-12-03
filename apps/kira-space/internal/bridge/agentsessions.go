package bridge

import (
	"sync"

	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/terminal"
)

// AgentSessionWire is terminal.AgentSession's wire projection.
type AgentSessionWire struct {
	TerminalID string `json:"terminalId"`
	Cwd        string `json:"cwd"`
}

// AgentSessionsEvent is ChannelAgentSessions' payload and the AgentSessions return shape.
type AgentSessionsEvent struct {
	Sessions []AgentSessionWire `json:"sessions"`
}

func toWireAgentSessions(sessions []terminal.AgentSession) []AgentSessionWire {
	out := make([]AgentSessionWire, len(sessions))
	for i, s := range sessions {
		out[i] = AgentSessionWire{TerminalID: s.ID, Cwd: s.Cwd}
	}
	return out
}

// AgentSessions is the boot-time hydrate: a window opened after sessions started needs a snapshot,
// since the channel only fires on change.
func (s *TerminalService) AgentSessions() AgentSessionsEvent {
	return AgentSessionsEvent{Sessions: toWireAgentSessions(s.Registry.AgentSessions())}
}

// agentSessionsMu orders snapshot and emit together so an older snapshot never lands last.
var agentSessionsMu sync.Mutex

// AgentSessionsChanged is Registry.OnChange's target. A function, not a method: Wails binds every
// exported method, and emit must never be renderer-triggerable.

func AgentSessionsChanged(e appevent.Emitter, reg *terminal.Registry) {
	agentSessionsMu.Lock()
	defer agentSessionsMu.Unlock()
	e.Emit(ChannelAgentSessions, AgentSessionsEvent{Sessions: toWireAgentSessions(reg.AgentSessions())})
}

// EmitAgentEvent is the HookOptions.OnEvent broadcast half; harness.AgentEvent's JSON tags already match
// ChannelAgentEvent, so it is emitted verbatim.
func EmitAgentEvent(e appevent.Emitter, ev harness.AgentEvent) {
	e.Emit(ChannelAgentEvent, ev)
}
