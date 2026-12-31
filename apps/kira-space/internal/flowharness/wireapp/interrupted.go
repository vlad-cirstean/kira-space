package wireapp

import (
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/internal/sidecar/client"
)

// StartKilled starts a backend in place of a stopped one and kills its process group after d,
// ready or not, as a machine that dies during a start.
func (a *App) StartKilled(d time.Duration) {
	a.t.Helper()
	if a.current() != nil {
		a.t.Fatal("wireapp: StartKilled with a backend running")
	}
	a.WindowMgr.reset()
	a.Shortcuts.Reset()
	p, out, in, gen := a.launch(false, false)
	a.expectEnd(p)
	kill := time.AfterFunc(d, func() { _ = syscall.Kill(-p.pid, syscall.SIGKILL) })
	defer kill.Stop()
	// The start goes on only while the shell answers; a kill before the hello fails the dial.
	conn, err := client.Dial(out, in, a.clientOptions(p, gen))
	if err == nil {
		a.mu.Lock()
		p.conn = conn
		a.mu.Unlock()
	}
	close(p.dialled)
	a.waitExit(p)
	a.forget(p)
}
