package loginshell

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"os"
	"regexp"
	"strings"
	"syscall"
	"time"

	"github.com/kirathecat/kira-studio/internal/procgroup"
)

const (
	probeMarker  = "__KIRA_ENV_PROBE__"
	probeTimeout = 5 * time.Second
	probeGrace   = time.Second
	probeMaxOut  = 1 << 20
)

var probeNameRe = regexp.MustCompile(`^[A-Za-z_][A-Za-z0-9_]*$`)

// ProbeEnv reads the named variables from the login shell (-l -i), since a Finder-launched app
// lacks what the profile exports.
func ProbeEnv(ctx context.Context, names []string) (map[string]string, error) {
	shell, login := ResolveShell(os.Getenv, IsExecutableFile)
	if !login {
		return nil, errors.New("loginshell: no login shell")
	}
	return probeShell(ctx, shell, os.Environ(), "", names)
}

// probeShell runs shell -l -i with env in its own session, so an interactive shell never grabs a
// terminal.
func probeShell(ctx context.Context, shell string, env []string, dir string, names []string) (map[string]string, error) {
	if len(names) == 0 {
		return map[string]string{}, nil
	}
	var script strings.Builder
	script.WriteString(`printf '\n` + probeMarker + `'`)
	for _, n := range names {
		if !probeNameRe.MatchString(n) {
			return nil, fmt.Errorf("loginshell: invalid variable name %q", n)
		}
		script.WriteString(`; if [ -n "${` + n + `+x}" ]; then printf '1%s\0' "$` + n + `"; else printf '0\0'; fi`)
	}
	var out cappedBuffer
	exit, err := procgroup.RunSession(ctx, []string{shell, "-l", "-i", "-c", script.String()}, procgroup.Opts{
		Dir: dir, Env: env, Stdout: &out, Timeout: probeTimeout, Grace: probeGrace,
		// A cancelled probe's output is dropped, and an interactive shell ignores SIGTERM.
		Kill: func(pid int, sig syscall.Signal) error {
			if ctx.Err() != nil {
				sig = syscall.SIGKILL
			}
			return procgroup.Kill(pid, sig)
		},
	})
	if err != nil {
		return nil, fmt.Errorf("loginshell: probe: %w", err)
	}
	if exit.TimedOut || exit.Cancelled {
		return nil, errors.New("loginshell: probe timed out")
	}
	b := out.buf.Bytes()
	i := bytes.LastIndex(b, []byte(probeMarker))
	if i < 0 {
		return nil, errors.New("loginshell: probe printed no marker")
	}
	parts := bytes.Split(b[i+len(probeMarker):], []byte{0})
	if len(parts) < len(names) {
		return nil, errors.New("loginshell: probe output is short")
	}
	res := make(map[string]string, len(names))
	for k, n := range names {
		if p := parts[k]; len(p) > 0 && p[0] == '1' {
			res[n] = string(p[1:])
		}
	}
	return res, nil
}

// cappedBuffer keeps the first probeMaxOut bytes and drops the rest.
type cappedBuffer struct{ buf bytes.Buffer }

func (c *cappedBuffer) Write(p []byte) (int, error) {
	if room := probeMaxOut - c.buf.Len(); room > 0 {
		c.buf.Write(p[:min(len(p), room)])
	}
	return len(p), nil
}
