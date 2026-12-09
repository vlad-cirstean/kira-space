// Command kira-runner is the Kira runner: a small static daemon that owns agent processes and
// survives the desktop. Usage:
//
//	kira-runner daemon --state <dir> [--idle <duration>]
//	kira-runner --stdio [--state <dir>]
//	kira-runner idle
//	kira-runner list [--home <dir>]
//	kira-runner stop [--home <dir>] [--grace <duration>]
//	kira-runner pack-bridge <service> desktop:<repoId>
//	kira-git push [branch] | pull | fetch | status   (this binary under the name kira-git)
//	kira-runner version
package main

import (
	"context"
	"errors"
	"flag"
	"fmt"
	"os"
	"os/signal"
	"path/filepath"
	"syscall"

	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/stopcli"
)

// version is stamped by the build (-X main.version).
var version = "dev"

func main() {
	if filepath.Base(os.Args[0]) == "kira-git" {
		os.Exit(runKiraGit(os.Args[1:]))
	}
	os.Exit(run(os.Args[1:]))
}

func run(args []string) int {
	if len(args) == 0 {
		return usage()
	}
	switch args[0] {
	case "daemon":
		return runDaemon(args[1:])
	case "--stdio":
		return runStdio(args[1:])
	case "idle":
		return runIdle()
	case "list", "stop":
		return stopcli.Run(args[0], args[1:], os.Stdout, os.Stderr)
	case "pack-bridge":
		return runPackBridge(args[1:])
	case "kira-git":
		return runKiraGit(args[1:])
	case "version":
		fmt.Println(version)
		return 0
	}
	return usage()
}

func usage() int {
	fmt.Fprintln(os.Stderr, "usage: kira-runner daemon --state <dir> [--idle <duration>] | --stdio [--state <dir>] | idle | list [--home <dir>] | stop [--home <dir>] [--grace <duration>] | version")
	return 2
}

// defaultState is the per-version daemon dir used when --state is absent.
func defaultState() (string, error) {
	home, err := os.UserHomeDir()
	if err != nil {
		return "", err
	}
	return filepath.Join(home, ".kira", "runner", version), nil
}

func runDaemon(args []string) int {
	fs := flag.NewFlagSet("daemon", flag.ContinueOnError)
	state := fs.String("state", "", "state dir")
	idle := fs.Duration("idle", daemon.DefaultIdleTimeout, "exit after this long with no session and no client")
	if err := fs.Parse(args); err != nil || *state == "" {
		return usage()
	}
	ctx, stop := signal.NotifyContext(context.Background(), syscall.SIGINT, syscall.SIGTERM)
	defer stop()
	err := daemon.Run(ctx, daemon.ServerConfig{State: *state, Version: version, IdleTimeout: *idle})
	switch {
	case err == nil, errors.Is(err, daemon.ErrAlreadyRunning):
		return 0 // a racing second start loses the lock and leaves
	}
	fmt.Fprintln(os.Stderr, "kira-runner:", err)
	return 1
}

func runStdio(args []string) int {
	fs := flag.NewFlagSet("stdio", flag.ContinueOnError)
	state := fs.String("state", "", "state dir (default $HOME/.kira/runner/<version>)")
	if err := fs.Parse(args); err != nil {
		return usage()
	}
	if *state == "" {
		d, err := defaultState()
		if err != nil {
			fmt.Fprintln(os.Stderr, "kira-runner:", err)
			return 1
		}
		*state = d
	}
	exe, err := os.Executable()
	if err != nil {
		fmt.Fprintln(os.Stderr, "kira-runner:", err)
		return 1
	}
	ctx, stop := signal.NotifyContext(context.Background(), syscall.SIGINT, syscall.SIGTERM)
	defer stop()
	opts := daemon.StdioOptions{State: *state, Start: func() error { return daemon.StartProcess(exe, *state) }}
	if err := daemon.RunStdio(ctx, opts, os.Stdin, os.Stdout); err != nil {
		fmt.Fprintln(os.Stderr, "kira-runner:", err)
		return 1
	}
	return 0
}

// runIdle is a container's PID 1: it sleeps, reaps orphans and exits on TERM or INT. It knows no
// daemon version, so a runner update never touches it.
func runIdle() int {
	sig := make(chan os.Signal, 8)
	signal.Notify(sig, syscall.SIGCHLD, syscall.SIGTERM, syscall.SIGINT)
	for s := range sig {
		if s != syscall.SIGCHLD {
			return 0
		}
		reap()
	}
	return 0
}

func reap() {
	for {
		var ws syscall.WaitStatus
		if pid, err := syscall.Wait4(-1, &ws, syscall.WNOHANG, nil); pid <= 0 || err != nil {
			return
		}
	}
}
