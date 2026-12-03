package bridge

import (
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/keepawake"
)

// KeepAwakeService composes the title-bar toggle and agent.keepAwakeWithAgents on one keepawake.Controller. The
// agent half is the package-level KeepAwakeRecompute, since Wails binds every exported method.
type KeepAwakeService struct {
	Emit   appcore.Emitter
	Toggle *keepawake.Toggle
	// AgentCount reports the live Claude Code sessions: terminal agent tabs plus running headless
	// ade sessions. Settings reads the stored setting fresh on every recompute.
	AgentCount func() int
	Settings   func() (model.Settings, error)

	mu      sync.Mutex
	agentOn bool
}

// KeepAwakeStatus is the wire projection every method below returns, and ChannelKeepAwake's payload.
type KeepAwakeStatus struct {
	Manual    bool   `json:"manual"`
	Supported bool   `json:"supported"`
	Error     string `json:"error"`
}

func toKeepAwakeStatus(st keepawake.State) KeepAwakeStatus {
	return KeepAwakeStatus{Manual: st.Manual, Supported: st.Supported, Error: st.Error}
}

// Status reads the service's current state — never starts or stops anything.
func (s *KeepAwakeService) Status() KeepAwakeStatus {
	return toKeepAwakeStatus(s.Toggle.State())
}

// KeepAwakeSetManualArgs is SetManual's request.
type KeepAwakeSetManualArgs struct {
	Enabled bool `json:"enabled"`
}

// SetManual flips the titlebar toggle and broadcasts the result to every window — Emit, not
// EmitTo, since the assertion is app-wide by definition.
func (s *KeepAwakeService) SetManual(args KeepAwakeSetManualArgs) KeepAwakeStatus {
	st := toKeepAwakeStatus(s.Toggle.SetManual(args.Enabled))
	s.Emit.Emit(ChannelKeepAwake, st)
	return st
}

// KeepAwakeSystemDidWake is shell.AttachSystemWake's trigger: release then reacquire while held, no-op while idle.
func KeepAwakeSystemDidWake(s *KeepAwakeService) {
	s.Toggle.Ctl.Rearm()
}

// KeepAwakeRecompute applies agent.keepAwakeWithAgents against the live session count and broadcasts when the agent
// reason flips. A read failure keeps the reason. mu spans the reads and Ctl.Set so callers cannot apply out of order.
func KeepAwakeRecompute(s *KeepAwakeService) {
	s.mu.Lock()
	settings, err := s.Settings()
	if err != nil {
		s.mu.Unlock()
		return
	}
	on := settings.Agent.KeepAwakeWithAgents && s.AgentCount() > 0
	changed := on != s.agentOn
	s.agentOn = on
	s.Toggle.Ctl.Set(keepawake.ReasonAgent, on)
	s.mu.Unlock()
	if changed {
		s.Emit.Emit(ChannelKeepAwake, toKeepAwakeStatus(s.Toggle.State()))
	}
}
