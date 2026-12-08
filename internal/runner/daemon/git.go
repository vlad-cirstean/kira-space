package daemon

import (
	"bufio"
	"bytes"
	"context"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/xtaci/smux"
)

// Git exec limits.
const (
	defaultGitTimeout = 10 * time.Minute
	maxGitTimeout     = time.Hour
	gitGrace          = 2 * time.Second
)

// gitEnv is added to every git the runner starts. No credential helper or askpass exists on a
// host, so a command that needs a login fails fast instead of waiting for a prompt.
var gitEnv = []string{
	"GIT_TERMINAL_PROMPT=0",
	"GIT_PAGER=cat",
	"GIT_EDITOR=true",
	"GIT_OPTIONAL_LOCKS=0",
	"LC_ALL=C",
}

var envKeyRe = regexp.MustCompile(`^GIT_[A-Z0-9_]{1,60}$`)

// deskSlot holds the latest desktop link: the one the daemon opens streams to.
type deskSlot struct {
	mu sync.Mutex
	c  *clientConn
}

func (d *deskSlot) set(c *clientConn) {
	d.mu.Lock()
	d.c = c
	d.mu.Unlock()
}

// clear drops c when it is still the desktop link, so a late close never removes a newer one.
func (d *deskSlot) clear(c *clientConn) {
	d.mu.Lock()
	if d.c == c {
		d.c = nil
	}
	d.mu.Unlock()
}

func (d *deskSlot) get() *clientConn {
	d.mu.Lock()
	defer d.mu.Unlock()
	return d.c
}

// streamOp serves the messages that own a whole stream: GitExec, PackStream, BridgeOpen,
// RoutedOp, OpStatus and StopAll. It reports whether m was one.
func (c *clientConn) streamOp(st *smux.Stream, br *bufio.Reader, m proto.Message) bool {
	switch m := m.(type) {
	case *proto.GitExec:
		c.gitExec(st, m)
	case *proto.PackStream:
		c.packStream(st, br, m)
	case *proto.BridgeOpen:
		c.bridge(st, br, m)
	case *proto.RoutedOp:
		c.routedOp(st, m)
	case *proto.OpStatus:
		c.opStatus(st)
	case *proto.StopAll:
		c.stopAll(st, m)
	default:
		return false
	}
	return true
}

func (c *clientConn) gitExec(st *smux.Stream, m *proto.GitExec) {
	res, err := runGit(c.ctx, c.s.cfg.UserEnv.Env(), m)
	if err != nil {
		_ = proto.WriteFrame(st, &proto.Error{Code: proto.CodeBadRequest, Message: err.Error()})
		return
	}
	_ = proto.WriteFrame(st, res)
}

// boundedBuf keeps the first max bytes and notes that more arrived. Write always succeeds, so a
// chatty git is never cut by a full buffer.
type boundedBuf struct {
	buf  bytes.Buffer
	max  int
	over bool
}

func (b *boundedBuf) Write(p []byte) (int, error) {
	n := len(p)
	if room := b.max - b.buf.Len(); room < n {
		b.over = true
		p = p[:max(room, 0)]
	}
	b.buf.Write(p)
	return n, nil
}

// gitChildEnv is the environment of one git child: the user environment, the hygiene variables,
// then the caller's GIT_* extras.
func gitChildEnv(base, extra []string) ([]string, error) {
	env := slices.Concat(base, gitEnv)
	for _, e := range extra {
		k, _, ok := strings.Cut(e, "=")
		if !ok || !envKeyRe.MatchString(k) {
			return nil, fmt.Errorf("env %q is not a GIT_ variable", k)
		}
		env = append(env, e)
	}
	return env, nil
}

func runGit(ctx context.Context, base []string, m *proto.GitExec) (*proto.GitResult, error) {
	if len(m.Args) == 0 {
		return nil, errors.New("git: no arguments")
	}
	if !filepath.IsAbs(m.Dir) {
		return nil, errors.New("git: dir must be absolute")
	}
	if fi, err := os.Stat(m.Dir); err != nil || !fi.IsDir() {
		return nil, fmt.Errorf("git: %s is not a directory", m.Dir)
	}
	if len(m.Stdin) > proto.MaxGitStdin {
		return nil, errors.New("git: stdin too large")
	}
	env, err := gitChildEnv(base, m.Env)
	if err != nil {
		return nil, err
	}
	timeout := defaultGitTimeout
	if m.TimeoutMs > 0 {
		timeout = min(time.Duration(m.TimeoutMs)*time.Millisecond, maxGitTimeout)
	}
	out, errb := &boundedBuf{max: proto.MaxGitStdout}, &boundedBuf{max: proto.MaxGitStderr}
	o := procgroup.Opts{Dir: m.Dir, Env: env, Stdout: out, Stderr: errb, Timeout: timeout, Grace: gitGrace}
	if len(m.Stdin) > 0 {
		o.Stdin = bytes.NewReader(m.Stdin)
	}
	exit, err := procgroup.RunSession(ctx, append([]string{"git", "--no-pager"}, m.Args...), o)
	if err != nil {
		return nil, fmt.Errorf("git: %w", err)
	}
	return &proto.GitResult{
		Code: exit.Code, Stdout: out.buf.Bytes(), Stderr: errb.buf.Bytes(),
		Truncated: out.over || errb.over, TimedOut: exit.TimedOut,
	}, nil
}
