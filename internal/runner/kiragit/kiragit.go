// Package kiragit is the `kira-git` command of a runner host: push, pull, fetch and status for a
// worktree that has no credentials. It sends the op to the host's daemon, which hands it to the
// user's desktop, or queues it while the desktop is away.
package kiragit

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
)

const usage = `usage: kira-git push [branch] | pull | fetch | status
  push [branch]  push the branch (default: the current one) to origin
  pull           fetch origin and fast-forward the current branch
  fetch          fetch origin
  status         queued and finished ops`

// Run executes one kira-git command. state is the daemon's state dir and cwd the worktree the
// agent works in. The result is the process exit code: 0 ok, 1 failed, 2 usage, 75 queued.
func Run(ctx context.Context, state, cwd string, args []string, stdout, stderr io.Writer) int {
	if len(args) == 0 {
		fmt.Fprintln(stderr, usage)
		return 2
	}
	cmd, rest := args[0], args[1:]
	maxArgs, ok := map[string]int{proto.OpPush: 1, proto.OpPull: 0, proto.OpFetch: 0, "status": 0}[cmd]
	if !ok || len(rest) > maxArgs {
		fmt.Fprintln(stderr, usage)
		return 2
	}
	conn, err := client.Dial(ctx, transport.UnixSocket{Path: daemon.SockPath(filepath.Clean(state))}, client.Options{KiraVersion: "kira-git"})
	if err != nil {
		fmt.Fprintln(stderr, "kira-git: the runner daemon is not reachable:", err)
		return 1
	}
	defer conn.Close()
	if cmd == "status" {
		return status(ctx, conn, stdout, stderr)
	}
	op, err := describe(ctx, cwd, cmd, rest)
	if err != nil {
		fmt.Fprintln(stderr, "kira-git:", err)
		return 1
	}
	done, err := conn.RoutedOp(ctx, op, func(line string) { fmt.Fprintln(stdout, line) })
	switch {
	case err != nil:
		fmt.Fprintln(stderr, "kira-git:", err)
		return 1
	case done.Queued:
		fmt.Fprintf(stdout, "desktop offline, queued as op %d\n", done.ID)
		return proto.ExitTempFail
	case done.Code != 0:
		fmt.Fprintf(stderr, "kira-git: %s failed (op %d)\n", cmd, done.ID)
	}
	return done.Code
}

// describe reads repo, worktree and branch from the worktree the command runs in.
func describe(ctx context.Context, cwd, cmd string, rest []string) (proto.RoutedOp, error) {
	op := proto.RoutedOp{Op: cmd}
	top, err := gitOut(ctx, cwd, "rev-parse", "--show-toplevel")
	if err != nil {
		return op, fmt.Errorf("not inside a git worktree: %w", err)
	}
	common, err := gitOut(ctx, cwd, "rev-parse", "--path-format=absolute", "--git-common-dir")
	if err != nil {
		return op, err
	}
	op.Dir, op.GitDir = top, common
	op.Repo = strings.TrimSuffix(filepath.Base(common), ".git")
	if op.Runner, err = os.Executable(); err != nil {
		return op, err
	}
	switch {
	case cmd == proto.OpPush && len(rest) == 1:
		op.Branch = rest[0]
	case cmd == proto.OpPush || cmd == proto.OpPull:
		if op.Branch, err = gitOut(ctx, cwd, "symbolic-ref", "--short", "-q", "HEAD"); err != nil {
			return op, errors.New("HEAD is detached: name a branch")
		}
	}
	return op, nil
}

func gitOut(ctx context.Context, dir string, args ...string) (string, error) {
	var out, errb bytes.Buffer
	exit, err := procgroup.RunSession(ctx, append([]string{"git"}, args...), procgroup.Opts{
		Dir: dir, Stdout: &out, Stderr: &errb, Timeout: 30 * time.Second, Grace: time.Second,
	})
	if err != nil {
		return "", err
	}
	if exit.Code != 0 {
		return "", fmt.Errorf("git %s: %s", args[0], strings.TrimSpace(errb.String()))
	}
	return strings.TrimSpace(out.String()), nil
}

func status(ctx context.Context, conn *client.Conn, stdout, stderr io.Writer) int {
	ops, err := conn.OpStatus(ctx)
	if err != nil {
		fmt.Fprintln(stderr, "kira-git:", err)
		return 1
	}
	if len(ops) == 0 {
		fmt.Fprintln(stdout, "no ops")
		return 0
	}
	for _, o := range ops {
		name := o.Op
		if o.Branch != "" {
			name += " " + o.Branch
		}
		fmt.Fprintf(stdout, "op %d %s (%s): %s", o.ID, name, o.Repo, o.State)
		if o.State == proto.OpFailed {
			fmt.Fprintf(stdout, " (exit %d)", o.Code)
		}
		fmt.Fprintln(stdout)
		for _, l := range o.Lines {
			fmt.Fprintln(stdout, "  "+l)
		}
	}
	return 0
}
