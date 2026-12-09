package runnertest

import (
	"context"
	"os"
	"os/signal"
	"syscall"

	"github.com/kirathecat/kira-studio/internal/runner/daemon"
)

// StdioMain runs the test binary as `kira-runner --stdio --state <dir>`, the command a Docker host
// execs. A package's TestMain calls it before Main; ok reports that args asked for the shim.
func StdioMain(args []string) (code int, ok bool) {
	if len(args) < 2 || args[1] != "--stdio" {
		return 0, false
	}
	rest := args[2:]
	if len(rest) != 2 || rest[0] != "--state" {
		return 2, true
	}
	state := rest[1]
	exe, err := os.Executable()
	if err != nil {
		return 1, true
	}
	ctx, stop := signal.NotifyContext(context.Background(), syscall.SIGINT, syscall.SIGTERM)
	defer stop()
	opts := daemon.StdioOptions{State: state, Start: func() error { return daemon.StartProcess(exe, state) }}
	if err := daemon.RunStdio(ctx, opts, os.Stdin, os.Stdout); err != nil {
		return 1, true
	}
	return 0, true
}
