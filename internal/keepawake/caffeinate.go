package keepawake

import (
	"fmt"
	"os"
	"os/exec"
	"strconv"
	"sync"
	"syscall"
)

// caffeinateFallbackPath is used only when LookPath cannot resolve the name — caffeinate ships at
// this fixed location on every macOS (internal/startupfail's own osascriptFallbackPath note,
// alert.go:15-19).
const caffeinateFallbackPath = "/usr/bin/caffeinate"

// caffeinateArgv is the whole command line, as a pure function so a golden-argv test can assert it
// byte for byte (internal/startupfail's TestAlertArgvGolden precedent):
//
//	-i   prevent idle sleep
//	-s   prevent system sleep (macOS honours this on AC power only — see ARCHITECTURE.md)
//	-w   exit when this app's own process does, so a crash (where no teardown runs) cannot orphan
//	     an assertion that keeps the machine awake forever
func caffeinateArgv(pid int) []string {
	return []string{"-i", "-s", "-w", strconv.Itoa(pid)}
}

// caffeinateDriver is the darwin Driver: spawns/kills `caffeinate -i -s -w <our pid>` as a child
// process.
type caffeinateDriver struct {
	mu       sync.Mutex
	cmd      *exec.Cmd
	expected bool
	onLost   func(error)

	// Not an exported option: nothing outside this package may choose what binary gets spawned.
	lookPath func(string) (string, error)
}

func newCaffeinateDriver() *caffeinateDriver {
	return &caffeinateDriver{lookPath: exec.LookPath}
}

// OnLost implements the Controller's own lossReporter capability (keepawake.go) — registered once,
// at construction, from Controller.New.
func (d *caffeinateDriver) OnLost(f func(error)) {
	d.mu.Lock()
	d.onLost = f
	d.mu.Unlock()
}

// Acquire resolves the binary fresh on every call (so a PATH change between launches is picked
// up), spawns it argv-only with no shell (the only variable in the line is our own pid — no
// renderer-controlled string anywhere in it), and hands the finished process to its own reaper
// goroutine rather than waiting here.
func (d *caffeinateDriver) Acquire() error {
	path, err := d.lookPath("caffeinate")
	if err != nil {
		path = caffeinateFallbackPath
	}

	cmd := exec.Command(path, caffeinateArgv(os.Getpid())...)
	cmd.SysProcAttr = &syscall.SysProcAttr{Setpgid: true}
	if err := cmd.Start(); err != nil {
		return fmt.Errorf("keepawake: start caffeinate: %w", err)
	}

	d.mu.Lock()
	d.cmd = cmd
	d.expected = false
	d.mu.Unlock()

	go d.reap(cmd)
	return nil
}

// reap is Acquire's goroutine, one per spawn: it blocks on Wait() (never called under Controller's
// lock) and, if Release did not request this exit, reports it through onLost, Controller's
// self-heal path.
func (d *caffeinateDriver) reap(cmd *exec.Cmd) {
	err := cmd.Wait()

	d.mu.Lock()
	var report bool
	if d.cmd == cmd {
		report = !d.expected
		d.cmd = nil
	}
	onLost := d.onLost
	d.mu.Unlock()

	if report && onLost != nil {
		onLost(err)
	}
}

// Release marks the current child expected-to-exit and kills it — idempotent, safe when nothing is
// running. The reaper goroutine still does the actual Wait().
func (d *caffeinateDriver) Release() {
	d.mu.Lock()
	cmd := d.cmd
	d.expected = true
	d.mu.Unlock()

	if cmd == nil || cmd.Process == nil {
		return
	}
	_ = cmd.Process.Kill()
}

func (d *caffeinateDriver) Supported() bool { return true }
