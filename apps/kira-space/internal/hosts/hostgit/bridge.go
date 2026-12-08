package hostgit

import (
	"bufio"
	"context"
	"crypto/subtle"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"net"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/internal/localsock"
	"github.com/kirathecat/kira-studio/internal/runner/pack"
)

// Bridge is the running app's end of `kira gitbridge`: the command in git's ext:: URL when the
// desktop fetches from a host. The shim git starts cannot reach a host link, so it dials this
// private socket (the askpass broker's pattern: 0700 dir, 0600 socket, random token) and the
// bridge relays the pack stream over the host's runner link.
type Bridge struct {
	ln   *localsock.Listener
	link Link
}

// Timings of the bridge.
const (
	bridgeHello = 10 * time.Second // the shim's request line
	bridgeGrace = 5 * time.Second  // git hanging up after the service ended
)

// NewBridge starts the socket. Close removes it.
func NewBridge(link Link) (*Bridge, error) {
	ln, err := localsock.Listen(localsock.Options{DirPrefix: "kira-gitbridge-", TokenBytes: 32})
	if err != nil {
		return nil, fmt.Errorf("hostgit: %w", err)
	}
	b := &Bridge{ln: ln, link: link}
	go ln.Serve(b.handle)
	return b, nil
}

func (b *Bridge) Close() error { return b.ln.Close() }

// Env is what a git spawn needs for its ext:: command to find this bridge.
func (b *Bridge) Env() []string {
	return []string{"KIRA_GITBRIDGE_SOCK=" + b.ln.SockPath, "KIRA_GITBRIDGE_TOKEN=" + b.ln.Token}
}

// URL is the ext:: URL that reaches hostRepo in host hostID. git runs it without a shell and
// splits on spaces, so no element may hold whitespace.
func (b *Bridge) URL(kira, hostID, hostRepo string) (string, error) {
	if err := checkID("host", hostID); err != nil {
		return "", err
	}
	for _, s := range []string{kira, hostRepo} {
		if s == "" || strings.ContainsAny(s, " \t\r\n%") {
			return "", fmt.Errorf("hostgit: %q cannot be part of an ext:: URL", s)
		}
	}
	return fmt.Sprintf("ext::%s gitbridge %s %%S %s", kira, hostID, hostRepo), nil
}

type bridgeRequest struct {
	Token    string `json:"token"`
	Host     string `json:"host"`
	Service  string `json:"service"`
	Repo     string `json:"repo"`
	Protocol string `json:"protocol,omitempty"`
}

type bridgeReply struct {
	OK    bool   `json:"ok"`
	Error string `json:"error,omitempty"`
}

func (b *Bridge) handle(c net.Conn) {
	defer c.Close()
	uc, ok := c.(*net.UnixConn)
	if !ok {
		return
	}
	_ = c.SetReadDeadline(time.Now().Add(bridgeHello))
	br := bufio.NewReader(c)
	line, err := br.ReadBytes('\n')
	if err != nil {
		return
	}
	_ = c.SetReadDeadline(time.Time{})
	var req bridgeRequest
	if json.Unmarshal(line, &req) != nil || subtle.ConstantTimeCompare([]byte(req.Token), []byte(b.ln.Token)) != 1 {
		reply(c, bridgeReply{Error: "refused"})
		return
	}
	ctx, cancel := context.WithCancel(context.Background())
	defer cancel()
	conn, err := b.link.Conn(ctx, req.Host)
	if err != nil {
		reply(c, bridgeReply{Error: err.Error()})
		return
	}
	pc, err := conn.PackStream(ctx, req.Service, req.Repo, req.Protocol)
	if err != nil {
		reply(c, bridgeReply{Error: err.Error()})
		return
	}
	defer pc.Close()
	if !reply(c, bridgeReply{OK: true}) {
		return
	}
	_ = pack.Relay(ctx, unixBuf{uc, br}, pc, bridgeGrace)
}

func reply(w io.Writer, r bridgeReply) bool {
	b, _ := json.Marshal(r)
	_, err := w.Write(append(b, '\n'))
	return err == nil
}

// unixBuf reads through br, which may hold bytes that followed the request line.
type unixBuf struct {
	*net.UnixConn
	r io.Reader
}

func (u unixBuf) Read(p []byte) (int, error) { return u.r.Read(p) }

// RunBridgeShim is `kira gitbridge <host> <service> <repo>`: git's ext:: helper. It reads the
// bridge's socket and token from env, asks for the pack stream and pipes in and out through it.
func RunBridgeShim(args, env []string, in io.Reader, out io.WriteCloser, errOut io.Writer) int {
	if len(args) != 3 {
		fmt.Fprintln(errOut, "usage: gitbridge <host> <service> <repo>")
		return 2
	}
	sock, token := envValue(env, "KIRA_GITBRIDGE_SOCK"), envValue(env, "KIRA_GITBRIDGE_TOKEN")
	if sock == "" || token == "" {
		fmt.Fprintln(errOut, "gitbridge: not started by Kira")
		return 1
	}
	if err := bridgeThrough(context.Background(), sock, bridgeRequest{
		Token: token, Host: args[0], Service: args[1], Repo: args[2], Protocol: envValue(env, "GIT_PROTOCOL"),
	}, in, out); err != nil {
		fmt.Fprintln(errOut, "gitbridge:", err)
		return 1
	}
	return 0
}

func envValue(env []string, key string) string {
	v := ""
	for _, e := range env {
		if s, ok := strings.CutPrefix(e, key+"="); ok {
			v = s
		}
	}
	return v
}

type stdioHalf struct {
	r io.Reader
	w io.WriteCloser
}

func (s stdioHalf) Read(p []byte) (int, error)  { return s.r.Read(p) }
func (s stdioHalf) Write(p []byte) (int, error) { return s.w.Write(p) }
func (s stdioHalf) CloseWrite() error           { return s.w.Close() }
func (s stdioHalf) Close() error                { return s.w.Close() }

func bridgeThrough(ctx context.Context, sock string, req bridgeRequest, in io.Reader, out io.WriteCloser) error {
	var d net.Dialer
	c, err := d.DialContext(ctx, "unix", sock)
	if err != nil {
		return fmt.Errorf("Kira is not running: %w", err)
	}
	defer c.Close()
	uc := c.(*net.UnixConn)
	b, _ := json.Marshal(req)
	if _, err := uc.Write(append(b, '\n')); err != nil {
		return err
	}
	br := bufio.NewReader(uc)
	line, err := br.ReadBytes('\n')
	if err != nil {
		return err
	}
	var r bridgeReply
	if err := json.Unmarshal(line, &r); err != nil {
		return err
	}
	if !r.OK {
		return errors.New(r.Error)
	}
	return pack.Relay(ctx, stdioHalf{in, out}, unixBuf{uc, br}, 0)
}
