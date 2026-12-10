package fswatch

import (
	"fmt"
	"os"
	"path/filepath"
	"sync/atomic"
	"syscall"
	"testing"
	"time"
)

// Report-only probe, opt-in via KIRA_WATCH_PERF=1: what a 10,000-file checkout inside a watched
// root costs in delivered events, rescans, debounced passes and CPU. Prints WATCHPERF lines.
func TestWatchPerf(t *testing.T) {
	if os.Getenv("KIRA_WATCH_PERF") != "1" {
		return
	}
	const dirs, perDir = 100, 100
	cpu := func() time.Duration {
		var r syscall.Rusage
		_ = syscall.Getrusage(syscall.RUSAGE_SELF, &r)
		return time.Duration(r.Utime.Nano() + r.Stime.Nano())
	}
	for _, scenario := range []string{"files-into-existing-dirs", "new-tree"} {
		root := t.TempDir()
		if scenario == "files-into-existing-dirs" {
			for d := range dirs {
				if err := os.Mkdir(filepath.Join(root, fmt.Sprintf("d%03d", d)), 0o755); err != nil {
					t.Fatal(err)
				}
			}
		}
		w, err := Watch(Options{Roots: []string{root}, MaxDepth: Unlimited})
		if err != nil {
			t.Fatal(err)
		}
		var events, rescans, creates, writes atomic.Int64
		var passes atomic.Int64
		deb := NewDebouncer(200*time.Millisecond, 2*time.Second, func() { passes.Add(1) })
		done := make(chan struct{})
		go func() {
			defer close(done)
			for ev := range w.Events() {
				events.Add(1)
				switch {
				case ev.Rescan:
					rescans.Add(1)
				case ev.Op.Has(Create):
					creates.Add(1)
				case ev.Op.Has(Write):
					writes.Add(1)
				}
				deb.Schedule()
			}
		}()
		c0, t0 := cpu(), time.Now()
		for d := range dirs {
			dir := filepath.Join(root, fmt.Sprintf("d%03d", d))
			if scenario == "new-tree" {
				if err := os.Mkdir(dir, 0o755); err != nil {
					t.Fatal(err)
				}
			}
			for f := range perDir {
				if err := os.WriteFile(filepath.Join(dir, fmt.Sprintf("f%03d.txt", f)), []byte("x\n"), 0o644); err != nil {
					t.Fatal(err)
				}
			}
		}
		writeDone := time.Since(t0)
		last, quietSince := events.Load(), time.Now()
		for time.Since(quietSince) < 600*time.Millisecond {
			time.Sleep(50 * time.Millisecond)
			if n := events.Load(); n != last {
				last, quietSince = n, time.Now()
			}
		}
		settled := time.Since(t0) - 600*time.Millisecond
		c1 := cpu()
		time.Sleep(300 * time.Millisecond)
		deb.Stop()
		_ = w.Close()
		<-done
		fmt.Printf("WATCHPERF %s files=%d events=%d creates=%d writes=%d rescans=%d debouncedPasses=%d writeMs=%d settledMs=%d cpuMs=%d\n",
			scenario, dirs*perDir, events.Load(), creates.Load(), writes.Load(), rescans.Load(), passes.Load(),
			writeDone.Milliseconds(), settled.Milliseconds(), (c1 - c0).Milliseconds())
	}
}
