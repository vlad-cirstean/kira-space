package github

import (
	"context"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"sync"
	"syscall"
	"testing"
	"time"
)

func TestBuildEnv_AppendsHygieneOntoBase(t *testing.T) {
	base := []string{"PATH=/usr/bin", "HOME=/home/kira"}
	got := buildEnv(base)
	want := append(slices.Clone(base), ghHygieneEnv...)
	if !slices.Equal(got, want) {
		t.Fatalf("buildEnv(%v) = %v, want %v", base, got, want)
	}
}

func TestGhHygieneEnv_NeverSetsAGitHubCredential(t *testing.T) {
	for _, kv := range ghHygieneEnv {
		key := strings.SplitN(kv, "=", 2)[0]
		if key == "GH_TOKEN" || key == "GITHUB_TOKEN" {
			t.Fatalf("ghHygieneEnv sets %q — this package must never set a GitHub credential", key)
		}
	}
}

func writeScript(t *testing.T, body string) string {
	t.Helper()
	dir := t.TempDir()
	path := filepath.Join(dir, "fake-gh")
	if err := os.WriteFile(path, []byte(body), 0o755); err != nil {
		t.Fatalf("write fake gh script: %v", err)
	}
	return path
}

func TestExecRunner_Run(t *testing.T) {
	script := writeScript(t, "#!/bin/sh\necho -n \"$1\"\necho -n \"|$GH_PROMPT_DISABLED|$NO_COLOR\" >&2\nexit 3\n")
	r := NewExecRunner()
	res, err := r.Run(context.Background(), script, Spec{Args: []string{"hello"}})
	if err != nil {
		t.Fatalf("Run: %v", err)
	}
	if string(res.Stdout) != "hello" {
		t.Fatalf("Stdout = %q, want %q", res.Stdout, "hello")
	}
	if string(res.Stderr) != "|1|1" {
		t.Fatalf("Stderr = %q, want hygiene env reflected", res.Stderr)
	}
	if res.ExitCode != 3 {
		t.Fatalf("ExitCode = %d, want 3", res.ExitCode)
	}
}

func TestExecRunner_TimeoutKillsProcess(t *testing.T) {
	script := writeScript(t, "#!/bin/sh\nsleep 30\necho done\n")
	r := NewExecRunner()
	start := time.Now()
	_, err := r.Run(context.Background(), script, Spec{Args: nil, Timeout: 50 * time.Millisecond})
	elapsed := time.Since(start)
	if elapsed > 5*time.Second {
		t.Fatalf("Run took %v, want well under the script's own 30s sleep", elapsed)
	}
	if err == nil {
		t.Fatal("Run returned nil error for a killed/timed-out process, want a non-nil error")
	}
}

func TestExecRunner_TimeoutKillsGroupOnceAndStopsEscalation(t *testing.T) {
	script := writeScript(t, "#!/bin/sh\nsleep 30\n")

	oldDelay := gracefulStopDelay
	gracefulStopDelay = 100 * time.Millisecond
	t.Cleanup(func() { gracefulStopDelay = oldDelay })

	var mu sync.Mutex
	var sigkillCalls int
	oldKillGroup := killGroup
	killGroup = func(pid int, sig syscall.Signal) error {
		if sig == syscall.SIGKILL {
			mu.Lock()
			sigkillCalls++
			mu.Unlock()
		}
		return oldKillGroup(pid, sig)
	}
	t.Cleanup(func() { killGroup = oldKillGroup })

	r := NewExecRunner()
	_, _ = r.Run(context.Background(), script, Spec{Args: nil, Timeout: 50 * time.Millisecond})

	// RunSession sends one group SIGKILL after Wait, before Run returns.
	count := func() int {
		mu.Lock()
		defer mu.Unlock()
		return sigkillCalls
	}
	if got := count(); got != 1 {
		t.Fatalf("SIGKILL attempts after Run = %d, want 1 (the post-Wait group kill)", got)
	}
	// No late escalation timer: a SIGKILL now could hit a reused pid.
	time.Sleep(3 * gracefulStopDelay)
	if got := count(); got != 1 {
		t.Fatalf("SIGKILL attempts after the grace delay = %d, want still 1", got)
	}
}
