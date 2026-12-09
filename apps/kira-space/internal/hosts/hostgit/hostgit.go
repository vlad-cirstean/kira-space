// Package hostgit is the desktop side of git for a host task: a bare mirror per repository, the
// pack streams between mirror and host, the gitbridge shim git's ext:: transport runs, seeding a
// new host repo, and a gitclient.Runner that executes git in the host. The desktop holds every
// credential; nothing here puts one in a host.
package hostgit

import (
	"context"
	"errors"
	"fmt"
	"regexp"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/internal/runner/client"
)

// ErrOffline means the host has no live runner link.
var ErrOffline = errors.New("host offline")

// Link yields the live runner link of a host, or ErrOffline.
type Link interface {
	Conn(ctx context.Context, hostID string) (*client.Conn, error)
}

// idRe is the shape of a host id and a repository id: they become path elements and URL parts.
var idRe = regexp.MustCompile(`^[A-Za-z0-9][A-Za-z0-9._-]{0,127}$`)

func checkID(kind, id string) error {
	if !idRe.MatchString(id) || strings.Contains(id, "..") {
		return fmt.Errorf("hostgit: bad %s id %q", kind, id)
	}
	return nil
}

// Error is a git command that exited non-zero.
type Error struct {
	Args   []string
	Code   int
	Stderr string
}

func (e *Error) Error() string {
	return fmt.Sprintf("git %s: exit %d: %s", strings.Join(e.Args, " "), e.Code, strings.TrimSpace(e.Stderr))
}

// Git runs the desktop's own git through gitclient's Runner seam.
type Git struct {
	Runner gitclient.Runner
	Path   string
}

// Run runs git in dir with extra env and returns stdout. A non-zero exit is an *Error.
func (g Git) Run(ctx context.Context, dir string, env []string, args ...string) (string, error) {
	out, _, err := g.RunAll(ctx, dir, env, args...)
	return out, err
}

// RunAll is Run that also returns stderr, which holds the lines a remote printed.
func (g Git) RunAll(ctx context.Context, dir string, env []string, args ...string) (stdout, stderr string, err error) {
	res, err := gitclient.Run(ctx, g.Runner, g.Path, gitclient.Spec{Dir: dir, Args: args, Env: env, Setsid: true})
	if err != nil {
		return "", "", err
	}
	if res.ExitCode != 0 {
		return string(res.Stdout), string(res.Stderr), &Error{Args: args, Code: res.ExitCode, Stderr: string(res.Stderr)}
	}
	return string(res.Stdout), string(res.Stderr), nil
}

// Exec runs git inside a host through its runner link.
type Exec struct {
	Link   Link
	HostID string
}

// Run runs `git <args>` in dir on the host and returns stdout. A non-zero exit is an *Error. Output
// past the runner's cap is an error, since a caller that parses it would act on a cut answer.
func (e Exec) Run(ctx context.Context, dir string, args ...string) (string, error) {
	res, err := e.Raw(ctx, dir, args, nil)
	if err != nil {
		return "", err
	}
	if res.Code != 0 {
		return string(res.Stdout), &Error{Args: args, Code: res.Code, Stderr: string(res.Stderr)}
	}
	return string(res.Stdout), nil
}
