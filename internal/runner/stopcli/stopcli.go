// Package stopcli is `kira-runner list` and `kira-runner stop`: they reach every running daemon
// under a runner home over its socket and never start one.
package stopcli

import (
	"context"
	"flag"
	"fmt"
	"io"
	"os"
	"path/filepath"
	"slices"
	"time"

	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/kirapaths"
	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
)

// StateEnv names a daemon state dir; its parent is the runner home.
const StateEnv = daemon.StateEnv

// answerTimeout bounds a dial and a list against one daemon.
const answerTimeout = 5 * time.Second

// Run is `kira-runner list|stop [--home <dir>] [--grace <duration>]`; cmd is list or stop.
func Run(cmd string, args []string, w, errw io.Writer) int {
	fs := flag.NewFlagSet(cmd, flag.ContinueOnError)
	fs.SetOutput(errw)
	home := fs.String("home", "", "runner home (default: parent of $KIRA_RUNNER_STATE, <KiraSpaceHome>/runner or $HOME/.kira/runner)")
	grace := fs.Duration("grace", 3*time.Second, "stop: how long a hangup may take before the kill")
	if err := fs.Parse(args); err != nil || fs.NArg() != 0 {
		return 2
	}
	if *home == "" {
		h, err := Home()
		if err != nil {
			fmt.Fprintln(errw, "kira-runner:", err)
			return 1
		}
		*home = h
	}
	if cmd == "list" {
		return list(context.Background(), w, errw, *home)
	}
	return stop(context.Background(), w, errw, *home, *grace)
}

// hostWorkRunner is the runner home on a host container's work volume.
const hostWorkRunner = "/kira/work/runner"

// Home is the runner home to scan: the parent of $KIRA_RUNNER_STATE, else the desktop's
// <KiraSpaceHome>/runner when it exists, else the work volume's runner home of a host container
// (/kira/work/runner, where its daemons keep state) when it exists, else $HOME/.kira/runner.
func Home() (string, error) {
	if s := os.Getenv(StateEnv); s != "" {
		return filepath.Dir(s), nil
	}
	if d := filepath.Join(kirapaths.SpaceHome(), "runner"); isDir(d) {
		return d, nil
	}
	if isDir(hostWorkRunner) {
		return hostWorkRunner, nil
	}
	h, err := os.UserHomeDir()
	if err != nil {
		return "", err
	}
	return filepath.Join(h, ".kira", "runner"), nil
}

func isDir(p string) bool {
	fi, err := fileservice.Host().Stat(p)
	return err == nil && fi.Dir
}

// running returns the versions under home whose daemon holds its lock.
func running(ctx context.Context, home string) ([]client.Version, error) {
	l := &client.Launcher{Home: home}
	all, err := l.Versions(ctx)
	if err != nil {
		return nil, err
	}
	return slices.DeleteFunc(all, func(v client.Version) bool { return !v.Running }), nil
}

func dial(ctx context.Context, dir string) (*client.Conn, error) {
	ctx, cancel := context.WithTimeout(ctx, answerTimeout)
	defer cancel()
	return client.Dial(ctx, transport.UnixSocket{Path: daemon.SockPath(dir)}, client.Options{KiraVersion: "cli"})
}

// list prints one line per running session of every running daemon:
// <version> <session> <kind|other> <owner> pid <pid> up <duration>. It returns 1 when a running
// daemon did not answer.
func list(ctx context.Context, w, errw io.Writer, home string) int {
	vs, err := running(ctx, home)
	if err != nil {
		fmt.Fprintln(errw, "kira-runner:", err)
		return 1
	}
	code := 0
	for _, v := range vs {
		conn, err := dial(ctx, v.Dir)
		if err != nil {
			fmt.Fprintf(errw, "%s: %v\n", v.Version, err)
			code = 1
			continue
		}
		lctx, cancel := context.WithTimeout(ctx, answerTimeout)
		all, err := conn.List(lctx)
		cancel()
		_ = conn.Close()
		if err != nil {
			fmt.Fprintf(errw, "%s: %v\n", v.Version, err)
			code = 1
			continue
		}
		for _, s := range all {
			if !s.Running {
				continue
			}
			kind, owner := s.Tag.Kind, s.Tag.Owner
			if kind == "" {
				kind = "other"
			}
			if owner == "" {
				owner = "-"
			}
			up := time.Duration(0)
			if s.StartMs > 0 {
				up = time.Since(time.UnixMilli(s.StartMs)).Truncate(time.Second)
			}
			fmt.Fprintf(w, "%s %s %s %s pid %d up %s\n", v.Version, s.Session, kind, owner, s.Pid, up)
		}
	}
	return code
}

// stop ends every session of every running daemon under home and closes the daemons, printing
// `<version>: stopped N`. It returns 1 when a running daemon did not answer.
func stop(ctx context.Context, w, errw io.Writer, home string, grace time.Duration) int {
	vs, err := running(ctx, home)
	if err != nil {
		fmt.Fprintln(errw, "kira-runner:", err)
		return 1
	}
	code := 0
	for _, v := range vs {
		conn, err := dial(ctx, v.Dir)
		if err != nil {
			fmt.Fprintf(errw, "%s: %v\n", v.Version, err)
			code = 1
			continue
		}
		sctx, cancel := context.WithTimeout(ctx, grace+30*time.Second)
		ids, err := conn.StopAll(sctx, grace, true)
		cancel()
		_ = conn.Close()
		if err != nil {
			fmt.Fprintf(errw, "%s: %v\n", v.Version, err)
			code = 1
			continue
		}
		fmt.Fprintf(w, "%s: stopped %d\n", v.Version, len(ids))
	}
	return code
}
