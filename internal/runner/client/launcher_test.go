package client

import (
	"context"
	"encoding/json"
	"errors"
	"flag"
	"os"
	"os/signal"
	"path/filepath"
	"syscall"
	"testing"

	"github.com/kirathecat/kira-studio/internal/runner/daemon"
)

// TestMain lets the test binary stand in for kira-runner: the launcher copies it and starts
// `<copy> daemon --state <dir>`.
func TestMain(m *testing.M) {
	if len(os.Args) > 1 && os.Args[1] == "daemon" {
		fs := flag.NewFlagSet("daemon", flag.ExitOnError)
		state := fs.String("state", "", "")
		_ = fs.Parse(os.Args[2:])
		ctx, stop := signal.NotifyContext(context.Background(), syscall.SIGTERM)
		defer stop()
		if err := daemon.Run(ctx, daemon.ServerConfig{State: *state, Version: "stand-in"}); err != nil && !errors.Is(err, daemon.ErrAlreadyRunning) {
			os.Exit(1)
		}
		return
	}
	os.Exit(m.Run())
}

// Launcher: install is atomic and idempotent, Transport starts a daemon from the installed copy,
// Versions sees it running, GC removes only idle dirs not kept.
func TestLauncherInstallStartGC(t *testing.T) {
	self, err := os.Executable()
	if err != nil {
		t.Fatal(err)
	}
	l := &Launcher{Home: t.TempDir(), Version: "v1", Source: self, Options: Options{KiraVersion: "test"}}
	exe, err := l.Install()
	if err != nil {
		t.Fatal(err)
	}
	fi, _ := os.Stat(exe)
	if fi.Mode().Perm() != 0o700 {
		t.Fatalf("binary mode %v, want 0700", fi.Mode().Perm())
	}
	if _, err := l.Install(); err != nil {
		t.Fatal(err)
	}
	if fi2, _ := os.Stat(exe); !fi2.ModTime().Equal(fi.ModTime()) {
		t.Fatal("matching binary was rewritten")
	}

	conn, err := Dial(context.Background(), l.Transport(), l.Options)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { stopStarted(t, l.Dir("v1")) })
	if got := conn.Info().RunnerVersion; got != "stand-in" {
		t.Fatalf("runner version %q", got)
	}
	_ = conn.Close()

	for _, v := range []string{"v0", "v-keep"} {
		if err := os.MkdirAll(l.Dir(v), 0o700); err != nil {
			t.Fatal(err)
		}
	}
	vs, err := l.Versions(context.Background())
	if err != nil || len(vs) != 3 {
		t.Fatalf("Versions = %+v, %v", vs, err)
	}
	for _, v := range vs {
		if running := v.Version == "v1"; v.Running != running || (running && v.Info == nil) {
			t.Fatalf("version %+v", v)
		}
	}
	removed, err := l.GC("v-keep")
	if err != nil || len(removed) != 1 || removed[0] != "v0" {
		t.Fatalf("GC removed %v, %v; want only v0", removed, err)
	}
}

// stopStarted ends the daemon the launcher started, by the pid in its state file.
func stopStarted(t *testing.T, state string) {
	t.Helper()
	b, err := os.ReadFile(filepath.Join(state, daemon.StateFile))
	if err != nil {
		return
	}
	var doc struct{ Pid int }
	if json.Unmarshal(b, &doc) == nil && doc.Pid > 0 {
		_ = syscall.Kill(doc.Pid, syscall.SIGTERM)
	}
	waitFor(t, "daemon exit", func() bool { return daemon.LockFree(state) })
}
