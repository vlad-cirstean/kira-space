package main

import (
	"context"
	"fmt"
	"os"
	"os/signal"
	"path/filepath"
	"strings"
	"syscall"

	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/kiragit"
	"github.com/kirathecat/kira-studio/internal/runner/stopcli"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
)

// stateEnv names the daemon state dir for helpers git starts (pack-bridge): git passes no flags
// through ext::, so the dir comes from the environment, else the same default --stdio uses.
const stateEnv = stopcli.StateEnv

// helperState is the state dir of the daemon a helper process talks to.
func helperState() (string, error) {
	if s := os.Getenv(stateEnv); s != "" {
		return s, nil
	}
	return defaultState()
}

// runPackBridge is `kira-runner pack-bridge <service> desktop:<repoId>`, the command in git's
// ext:: URL on the host. It pipes git's pack protocol through the daemon to the desktop.
func runPackBridge(args []string) int {
	if len(args) != 2 || !strings.HasPrefix(args[1], "desktop:") {
		fmt.Fprintln(os.Stderr, "usage: kira-runner pack-bridge <service> desktop:<repoId>")
		return 2
	}
	state, err := helperState()
	if err != nil {
		fmt.Fprintln(os.Stderr, "kira-runner:", err)
		return 1
	}
	ctx, stop := signal.NotifyContext(context.Background(), syscall.SIGINT, syscall.SIGTERM)
	defer stop()
	tr := transport.UnixSocket{Path: daemon.SockPath(filepath.Clean(state))}
	if err := client.RunPackBridge(ctx, tr, args[0], strings.TrimPrefix(args[1], "desktop:"), os.Getenv("GIT_PROTOCOL"), os.Stdin, os.Stdout); err != nil {
		fmt.Fprintln(os.Stderr, "kira-runner pack-bridge:", err)
		return 1
	}
	return 0
}

// runKiraGit is `kira-git <push|pull|fetch|status>`: argv[0] kira-git (a symlink to this binary
// in the host image) or `kira-runner kira-git`.
func runKiraGit(args []string) int {
	state, err := helperState()
	if err != nil {
		fmt.Fprintln(os.Stderr, "kira-git:", err)
		return 1
	}
	cwd, err := os.Getwd()
	if err != nil {
		fmt.Fprintln(os.Stderr, "kira-git:", err)
		return 1
	}
	ctx, stop := signal.NotifyContext(context.Background(), syscall.SIGINT, syscall.SIGTERM)
	defer stop()
	return kiragit.Run(ctx, filepath.Clean(state), cwd, args, os.Stdout, os.Stderr)
}
