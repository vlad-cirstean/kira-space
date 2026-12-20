package bridge

import (
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/terminal"
)

// ReviewAgentMove names the orchestrator terminal the caller hands to the review window.
type ReviewAgentMove struct {
	SessionID  string       `json:"sessionId"`
	TerminalID string       `json:"terminalId"`
	Terminal   *TabTerminal `json:"terminal"`
}

// OpenReviewWindowArgs opens or focuses a branch's review window; Agent moves the caller's
// orchestrator terminal into it.
type OpenReviewWindowArgs struct {
	BranchID  string           `json:"branchId"`
	WindowKey string           `json:"windowKey"`
	Agent     *ReviewAgentMove `json:"agent"`
}

type ReviewWindowResult struct {
	Opened     bool `json:"opened"`
	AgentMoved bool `json:"agentMoved"`
}

// ReviewAgentArrival is a terminal handed to a window; Terminal is absent when no window kept a
// snapshot (a close that could not flush).
type ReviewAgentArrival struct {
	TerminalID string       `json:"terminalId"`
	Cwd        string       `json:"cwd"`
	Terminal   *TabTerminal `json:"terminal,omitempty"`
}

type ReturnReviewAgentArgs struct {
	WindowKey  string       `json:"windowKey"`
	TerminalID string       `json:"terminalId"`
	Terminal   *TabTerminal `json:"terminal"`
}

// ReviewAgents hands a task's orchestrator terminal between the window that runs it and the review
// window, in memory: review windows never survive a restart and agents reattach unowned after one.
type ReviewAgents struct {
	Registry *terminal.Registry
	Emit     appcore.Emitter
	// WindowLive reports whether key is an open window.
	WindowLive func(key string) bool
	// Session reads a stored agent session.
	Session func(id string) (*model.AdeSession, error)

	mu    sync.Mutex
	homes map[string]string // review window -> the window that opened it or its agent came from
	inbox map[string][]ReviewAgentArrival
}

func (a *ReviewAgents) cwdOf(id string) string {
	for _, s := range a.Registry.AgentSessions() {
		if s.ID == id {
			return s.Cwd
		}
	}
	return ""
}

func (a *ReviewAgents) push(key string, in ReviewAgentArrival) {
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.inbox == nil {
		a.inbox = map[string][]ReviewAgentArrival{}
	}
	a.inbox[key] = append(a.inbox[key], in)
}

// Out moves the caller's running orchestrator of taskID into review window reviewKey; false when
// the session is not that, or the caller does not own its terminal.
func (a *ReviewAgents) Out(taskID, reviewKey, from string, mv ReviewAgentMove, existing bool) bool {
	if a.Registry == nil || a.Session == nil {
		return false
	}
	if existing && (a.WindowLive == nil || !a.WindowLive(reviewKey)) {
		return false
	}
	rec, err := a.Session(mv.SessionID)
	if err != nil || rec == nil || rec.TaskID != taskID || rec.Mode != model.AdeSessionModeTUI ||
		rec.State != model.AdeSessionStateRunning || rec.Name != "" || rec.TerminalID != mv.TerminalID {
		return false
	}
	if owner, ok := a.Registry.WindowOf(mv.TerminalID); !ok || owner != from || from == reviewKey {
		return false
	}
	if !a.Registry.Reown(mv.TerminalID, from, reviewKey) {
		return false
	}
	a.mu.Lock()
	if a.homes == nil {
		a.homes = map[string]string{}
	}
	a.homes[reviewKey] = from
	a.mu.Unlock()
	a.push(reviewKey, ReviewAgentArrival{TerminalID: mv.TerminalID, Cwd: a.cwdOf(mv.TerminalID), Terminal: mv.Terminal})
	if existing {
		a.Emit.EmitTo(reviewKey, adewire.ChannelReviewAgent, nil)
	}
	return true
}

// Opened records a freshly opened review window and the window that opened it, so Closing hands
// back any agent started inside it, not only one moved in.
func (a *ReviewAgents) Opened(reviewKey, from string) {
	a.mu.Lock()
	defer a.mu.Unlock()
	if a.homes == nil {
		a.homes = map[string]string{}
	}
	if _, ok := a.homes[reviewKey]; !ok {
		a.homes[reviewKey] = from
	}
}

// Take pops key's oldest arrival; nil when none.
func (a *ReviewAgents) Take(key string) *ReviewAgentArrival {
	a.mu.Lock()
	defer a.mu.Unlock()
	q := a.inbox[key]
	if len(q) == 0 {
		return nil
	}
	in := q[0]
	if len(q) == 1 {
		delete(a.inbox, key)
	} else {
		a.inbox[key] = q[1:]
	}
	return &in
}

// Back returns a terminal key holds to the window its agent came from; with that window gone it
// waits unowned like a reattached agent.
func (a *ReviewAgents) Back(args ReturnReviewAgentArgs) error {
	if owner, ok := a.Registry.WindowOf(args.TerminalID); !ok || owner != args.WindowKey {
		return ipcerr.Contract("terminal %s belongs to another window", args.TerminalID)
	}
	a.mu.Lock()
	home := a.homes[args.WindowKey]
	a.mu.Unlock()
	if home != "" && a.WindowLive != nil && a.WindowLive(home) {
		if a.Registry.Reown(args.TerminalID, args.WindowKey, home) {
			a.push(home, ReviewAgentArrival{TerminalID: args.TerminalID, Cwd: a.cwdOf(args.TerminalID), Terminal: args.Terminal})
			a.Emit.EmitTo(home, adewire.ChannelReviewAgent, nil)
		}
		return nil
	}
	a.Registry.Reown(args.TerminalID, args.WindowKey, "")
	return nil
}

// Closing runs before key's terminals close: a review window's agents, and any terminal handed to
// a window that never took it, go home or wait unowned instead of dying with the window.
func (a *ReviewAgents) Closing(key string) {
	a.mu.Lock()
	home, review := a.homes[key]
	pending := a.inbox[key]
	delete(a.homes, key)
	delete(a.inbox, key)
	a.mu.Unlock()
	var moved []string
	switch {
	case review:
		moved = a.Registry.Unown(key)
	case len(pending) > 0:
		only := make([]string, len(pending))
		for i, p := range pending {
			only[i] = p.TerminalID
		}
		moved = a.Registry.Unown(key, only...)
	}
	if !review || home == "" || a.WindowLive == nil || !a.WindowLive(home) {
		return
	}
	for _, id := range moved {
		if a.Registry.Reown(id, "", home) {
			a.push(home, ReviewAgentArrival{TerminalID: id, Cwd: a.cwdOf(id)})
			a.Emit.EmitTo(home, adewire.ChannelReviewAgent, nil)
		}
	}
}
