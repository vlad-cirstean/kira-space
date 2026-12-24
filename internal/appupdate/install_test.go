package appupdate

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// These tests earn their keep: process-lifecycle concurrency (hand-off ordering, cancellation,
// whole-group kill).

func newTestInstaller(t *testing.T, script string) (*Installer, string) {
	t.Helper()
	dir := t.TempDir()
	logPath := filepath.Join(dir, "install.log")
	i := &Installer{
		app:     Space,
		running: "1.0.0",
		shell:   "/bin/sh",
		logPath: logPath,
		fetch: func(ctx context.Context) ([]byte, error) {
			return []byte(script), nil
		},
	}
	return i, dir
}

func killIfAlive(t *testing.T, pid int) {
	t.Cleanup(func() {
		_ = procgroup.Kill(pid, syscall.SIGKILL)
	})
}

func readPidFile(t *testing.T, path string) int {
	t.Helper()
	var pid int
	testx.WaitUntil(t, 2*time.Second, func() bool {
		data, err := os.ReadFile(path)
		if err != nil || len(strings.TrimSpace(string(data))) == 0 {
			return false
		}
		p, err := strconv.Atoi(strings.TrimSpace(string(data)))
		if err != nil {
			return false
		}
		pid = p
		return true
	})
	return pid
}

func TestInstaller_Stage_HandsOffOnStaged(t *testing.T) {
	dir := t.TempDir()
	selfPidFile := filepath.Join(dir, "self.pid")
	script := fmt.Sprintf("#!/bin/sh\n%s\necho $$ > %q\nprintf 'staged v9.9.9\\n' >&3\nexec 3>&-\nsleep 30\n",
		installContract, selfPidFile)

	i, _ := newTestInstaller(t, script)

	done := make(chan error, 1)
	start := time.Now()
	go func() { done <- i.Stage(context.Background(), "v9.9.9") }()

	select {
	case err := <-done:
		if err != nil {
			t.Fatalf("Stage() = %v, want nil", err)
		}
	case <-time.After(2 * time.Second):
		t.Fatal("Stage did not return within 2s of the staged hand-off")
	}
	if elapsed := time.Since(start); elapsed > 2*time.Second {
		t.Fatalf("Stage took %s, want <= 2s", elapsed)
	}

	pid := readPidFile(t, selfPidFile)
	killIfAlive(t, pid)
	if !testx.ProcessAlive(pid) {
		t.Fatal("script process is gone, want it still alive (outliving the handshake)")
	}

	i.mu.Lock()
	state := i.state
	i.mu.Unlock()
	if state != stateHandedOff {
		t.Fatalf("state = %v, want stateHandedOff", state)
	}
}

func TestInstaller_Stage_PassesTagAndRefusesOtherStaged(t *testing.T) {
	dir := t.TempDir()
	argvFile := filepath.Join(dir, "argv")
	script := fmt.Sprintf("#!/bin/sh\n%s\necho \"$@\" > %q\nprintf 'staged v1.2.3\\n' >&3\n", installContract, argvFile)
	i, _ := newTestInstaller(t, script)

	err := i.Stage(context.Background(), "v9.9.9")
	if err == nil || !strings.Contains(err.Error(), "installer staged v1.2.3, want v9.9.9") {
		t.Fatalf("Stage() = %v, want a wrong-tag refusal", err)
	}
	argv, _ := os.ReadFile(argvFile)
	if !strings.Contains(string(argv), "--tag=v9.9.9") {
		t.Fatalf("script argv = %q, want --tag=v9.9.9", argv)
	}
}

func TestInstaller_Stage_ReportsScriptFailure(t *testing.T) {
	script := fmt.Sprintf("#!/bin/sh\n%s\necho 'ERROR: boom' >&2\nexit 1\n", installContract)
	i, _ := newTestInstaller(t, script)

	err := i.Stage(context.Background(), "v9.9.9")
	if err == nil {
		t.Fatal("Stage() = nil, want an error")
	}
	if !strings.Contains(err.Error(), "boom") {
		t.Fatalf("Stage() error = %q, want it to contain %q", err.Error(), "boom")
	}

	i.mu.Lock()
	state := i.state
	i.mu.Unlock()
	if state != stateIdle {
		t.Fatalf("state = %v, want stateIdle after a reported failure", state)
	}
}

func TestInstaller_Cancel_KillsWholeGroup(t *testing.T) {
	dir := t.TempDir()
	selfPidFile := filepath.Join(dir, "self.pid")
	childPidFile := filepath.Join(dir, "child.pid")
	script := fmt.Sprintf("#!/bin/sh\n%s\necho $$ > %q\nsleep 30 &\necho $! > %q\nwait\n",
		installContract, selfPidFile, childPidFile)

	i, _ := newTestInstaller(t, script)

	done := make(chan error, 1)
	go func() { done <- i.Stage(context.Background(), "v9.9.9") }()

	selfPid := readPidFile(t, selfPidFile)
	childPid := readPidFile(t, childPidFile)
	killIfAlive(t, selfPid)
	killIfAlive(t, childPid)

	i.Cancel()

	select {
	case err := <-done:
		ie := testx.AsIpcErr(t, err)
		if ie.Code != "E_CANCELLED" {
			t.Fatalf("Stage() code = %q, want E_CANCELLED", ie.Code)
		}
	case <-time.After(12 * time.Second):
		t.Fatal("Stage did not return within 12s of Cancel")
	}

	testx.WaitUntil(t, 2*time.Second, func() bool { return !testx.ProcessAlive(selfPid) })
	testx.WaitUntil(t, 2*time.Second, func() bool { return !testx.ProcessAlive(childPid) })
}

// A wrong pid breaks updates in the field with no local sign.
func TestInstaller_Stage_WaitPID(t *testing.T) {
	for name, tc := range map[string]struct{ given, want int }{
		"host process": {given: 4242, want: 4242},
		"own process":  {given: 0, want: os.Getpid()},
	} {
		t.Run(name, func(t *testing.T) {
			dir := t.TempDir()
			argFile := filepath.Join(dir, "arg")
			script := fmt.Sprintf("#!/bin/sh\n%s\nprintf '%%s' \"$1\" > %q\nprintf 'staged v9.9.9\\n' >&3\n",
				installContract, argFile)
			i := NewInstaller(Space, "1.0.0", tc.given)
			i.logPath = filepath.Join(dir, "install.log")
			i.fetch = func(context.Context) ([]byte, error) { return []byte(script), nil }

			if err := i.Stage(context.Background(), "v9.9.9"); err != nil {
				t.Fatalf("Stage() = %v, want nil", err)
			}
			got, err := os.ReadFile(argFile)
			if err != nil {
				t.Fatal(err)
			}
			if want := "--wait-pid=" + strconv.Itoa(tc.want); string(got) != want {
				t.Fatalf("script got %q, want %q", got, want)
			}
		})
	}
}
