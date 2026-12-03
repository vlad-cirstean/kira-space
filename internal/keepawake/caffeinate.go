package keepawake

import (
	"fmt"
	"os"
	"os/exec"
	"strconv"
	"sync"
	"syscall"
)

// caffeinateFallbackPath is used only when LookPath cannot resolve the name: caffeinate ships at
// this fixed path on every macOS.
const caffeinateFallbackPath = "/usr/bin/caffeinate"

// caffeinateArgv: `-i` blocks idle sleep, `-s` system sleep (AC only), `-w` exits with this app so
// a crash cannot orphan the assertion.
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

// Acquire resolves the binary fresh each call, spawns it argv-only with no shell, and hands it to a
// reaper goroutine.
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

// reap blocks on Wait() (never under Controller's lock) and reports an exit Release did not request
// through onLost, the self-heal path.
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
