package daemon

import (
	"bufio"
	"context"
	"errors"
	"fmt"
	"io"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/pack"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/xtaci/smux"
)

// Timings of pack streams.
const (
	packGrace   = 5 * time.Second  // a client that never hangs up after the service ended
	bridgeReady = 30 * time.Second // the desktop's answer to a reverse PackStream
	maxPackErr  = 4 << 10
)

var protocolRe = regexp.MustCompile(`^[a-z0-9=:]{1,64}$`)

// bufStream reads through br, which may already hold bytes that followed the first frame.
type bufStream struct {
	*smux.Stream
	r io.Reader
}

func (b bufStream) Read(p []byte) (int, error) { return b.r.Read(p) }

// packEnv is the environment of a git service child: the user environment (receive-pack runs
// pre-receive and post-receive hooks), then the hygiene variables.
func packEnv(base []string, protocol string) ([]string, error) {
	env := slices.Concat(base, gitEnv)
	if protocol != "" {
		if !protocolRe.MatchString(protocol) {
			return nil, errors.New("pack: bad protocol value")
		}
		env = append(env, "GIT_PROTOCOL="+protocol)
	}
	return env, nil
}

// validRepo accepts an absolute path of a git directory or a worktree.
func validRepo(ctx context.Context, base []string, repo string) error {
	if !filepath.IsAbs(repo) {
		return errors.New("pack: repo must be an absolute path")
	}
	res, err := runGit(ctx, base, &proto.GitExec{Dir: repo, Args: []string{"rev-parse", "--git-dir"}, TimeoutMs: 10000})
	if err != nil {
		return fmt.Errorf("pack: %s is not a git directory: %w", repo, err)
	}
	if res.Code != 0 {
		return fmt.Errorf("pack: %s is not a git repository: %s", repo, strings.TrimSpace(string(res.Stderr)))
	}
	return nil
}

func okService(s string) bool { return s == proto.ServiceUploadPack || s == proto.ServiceReceivePack }

func replyErr(w io.Writer, code string, err error) {
	_ = proto.WriteFrame(w, &proto.Error{Code: code, Message: err.Error()})
}

// packStream runs a git service on the stream's bytes. After PackReady the stream is raw.
func (c *clientConn) packStream(st *smux.Stream, br *bufio.Reader, m *proto.PackStream) {
	if !okService(m.Service) {
		replyErr(st, proto.CodeBadRequest, fmt.Errorf("pack: service %q is not allowed", m.Service))
		return
	}
	base := c.s.cfg.UserEnv.Env()
	env, err := packEnv(base, m.Protocol)
	if err == nil {
		err = validRepo(c.ctx, base, m.Repo)
	}
	if err != nil {
		replyErr(st, proto.CodeBadRequest, err)
		return
	}
	var stderr boundedBuf
	stderr.max = maxPackErr
	svc, err := pack.Start(c.ctx, []string{"git", strings.TrimPrefix(m.Service, "git-"), m.Repo}, env, "", &stderr, gitGrace)
	if err != nil {
		replyErr(st, proto.CodeInternal, err)
		return
	}
	if err := proto.WriteFrame(st, &proto.PackReady{}); err != nil {
		_ = svc.Close()
		_ = svc.Wait()
		return
	}
	relayErr := pack.Relay(c.ctx, bufStream{st, br}, svc, packGrace)
	_ = svc.Close()
	waitErr := svc.Wait()
	if waitErr != nil || relayErr != nil {
		c.s.log.Info("pack stream ended", "service", m.Service, "repo", m.Repo,
			"exit", fmt.Sprint(waitErr), "relay", fmt.Sprint(relayErr), "stderr", strings.TrimSpace(stderr.buf.String()))
	}
}

// bridge opens a reverse PackStream to the desktop for a process on this host and relays bytes.
func (c *clientConn) bridge(st *smux.Stream, br *bufio.Reader, m *proto.BridgeOpen) {
	desk := c.s.desk.get()
	if desk == nil {
		replyErr(st, proto.CodeUnavailable, errors.New("desktop offline"))
		return
	}
	if !okService(m.Service) {
		replyErr(st, proto.CodeBadRequest, fmt.Errorf("pack: service %q is not allowed", m.Service))
		return
	}
	ds, err := desk.mux.OpenStream()
	if err != nil {
		replyErr(st, proto.CodeUnavailable, errors.New("desktop offline"))
		return
	}
	defer ds.Close()
	dbr := bufio.NewReader(ds)
	_ = ds.SetReadDeadline(time.Now().Add(bridgeReady))
	req := &proto.PackStream{Service: m.Service, Repo: m.Repo, Protocol: m.Protocol}
	var reply proto.Message
	if err = proto.WriteFrame(ds, req); err == nil {
		reply, err = proto.ReadFrame(dbr)
	}
	if err != nil {
		replyErr(st, proto.CodeUnavailable, fmt.Errorf("desktop did not answer: %w", err))
		return
	}
	_ = ds.SetReadDeadline(time.Time{})
	if e, ok := reply.(*proto.Error); ok {
		_ = proto.WriteFrame(st, e)
		return
	}
	if _, ok := reply.(*proto.PackReady); !ok {
		replyErr(st, proto.CodeInternal, errors.New("desktop sent an unexpected answer"))
		return
	}
	if proto.WriteFrame(st, &proto.PackReady{}) != nil {
		return
	}
	_ = pack.Relay(c.ctx, bufStream{st, br}, bufStream{ds, dbr}, packGrace)
}
