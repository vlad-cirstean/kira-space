package bridge

import (
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/keepawake"
)

// KeepAwakeService composes the title-bar toggle and agent setting; the agent half is package-level
// KeepAwakeRecompute, unbound.
type KeepAwakeService struct {
	Emit   appcore.Emitter
	Toggle *keepawake.Toggle
	// AgentCount reports live agent tabs plus running headless ade sessions; Settings reads the
	// stored setting fresh.
	AgentCount func() int
	Settings   func() (model.Settings, error)

	mu      sync.Mutex
	agentOn bool
}

// KeepAwakeStatus is every method's wire projection and ChannelKeepAwake's payload.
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

// SetManual flips the titlebar toggle and broadcasts to every window with Emit, since the assertion
// is app-wide.
func (s *KeepAwakeService) SetManual(args KeepAwakeSetManualArgs) KeepAwakeStatus {
	st := toKeepAwakeStatus(s.Toggle.SetManual(args.Enabled))
	s.Emit.Emit(ChannelKeepAwake, st)
	return st
}

// KeepAwakeSystemDidWake is shell.AttachSystemWake's trigger: release then reacquire while held,
// no-op while idle.
func KeepAwakeSystemDidWake(s *KeepAwakeService) {
	s.Toggle.Ctl.Rearm()
}

// KeepAwakeRecompute applies agent.keepAwakeWithAgents to the live session count; mu keeps reads
// and Ctl.Set in order.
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
