package bridge

import (
	"context"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// launchAckTimeout bounds a phone request's wait for the desktop to open a launch.
const launchAckTimeout = 20 * time.Second

// WindowOpenLaunchEvent asks one window to open a launch's terminal, since PTYs belong to windows.
type WindowOpenLaunchEvent struct {
	Launch   adewire.Launch `json:"launch"`
	TaskID   string         `json:"taskId"`
	BranchID string         `json:"branchId"`
	// Background opens the terminal without selecting its session: Kira started the agent, the user
	// did not ask to look at it.
	Background bool `json:"background,omitempty"`
}

// WindowLaunches pairs a phone-started launch with the desktop window opening its terminal.
type WindowLaunches struct {
	Emit appcore.Emitter
	// Window picks the window that opens the terminal; false means none is open.
	Window func() (string, bool)
	// Timeout overrides launchAckTimeout (tests).
	Timeout time.Duration

	mu      sync.Mutex
	waiters map[string]chan string
}

// Open sends a launch to a window and waits; a non-empty ack is its failure text.
func (m *WindowLaunches) Open(ctx context.Context, launch adewire.Launch, taskID, branchID string) error {
	return m.open(ctx, launch, taskID, branchID, false)
}

// OpenBackground is Open for a launch Kira started on its own: the window opens the terminal and
// keeps its selection.
func (m *WindowLaunches) OpenBackground(ctx context.Context, launch adewire.Launch, taskID, branchID string) error {
	return m.open(ctx, launch, taskID, branchID, true)
}

// Require fails when no window is open. A caller checks it before preparing a launch, so a refusal
// leaves no pending intent behind.
func (m *WindowLaunches) Require() error {
	if _, ok := m.Window(); !ok {
		return errNoWindow()
	}
	return nil
}

func errNoWindow() error {
	return ipcerr.T(ipcerr.CodeUnavailable, "backend.space.windowLaunch.noWindow.body", nil)
}

func (m *WindowLaunches) open(ctx context.Context, launch adewire.Launch, taskID, branchID string, background bool) error {
	key, ok := m.Window()
	if !ok {
		return errNoWindow()
	}
	ch := make(chan string, 1)
	m.mu.Lock()
	if m.waiters == nil {
		m.waiters = map[string]chan string{}
	}
	m.waiters[launch.TerminalID] = ch
	m.mu.Unlock()
	defer func() {
		m.mu.Lock()
		delete(m.waiters, launch.TerminalID)
		m.mu.Unlock()
	}()

	m.Emit.EmitTo(key, ChannelMobileOpenLaunch, WindowOpenLaunchEvent{Launch: launch, TaskID: taskID, BranchID: branchID, Background: background})
	wait := m.Timeout
	if wait == 0 {
		wait = launchAckTimeout
	}
	timeout := time.NewTimer(wait)
	defer timeout.Stop()
	select {
	case msg := <-ch:
		if msg != "" {
			return ipcerr.BadRequest(msg)
		}
		return nil
	case <-timeout.C:
		return ipcerr.T(ipcerr.CodeTimeout, "backend.space.windowLaunch.timeout.body", nil)
	case <-ctx.Done():
		return ctx.Err()
	}
}

// Ack resolves the waiter for terminalID; an unknown id (a late ack) is a no-op.
func (m *WindowLaunches) Ack(terminalID, errText string) {
	m.mu.Lock()
	ch := m.waiters[terminalID]
	m.mu.Unlock()
	if ch == nil {
		return
	}
	select {
	case ch <- errText:
	default:
	}
}
