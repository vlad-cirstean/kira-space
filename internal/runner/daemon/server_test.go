package daemon

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"io"
	"net"
	"net/http"
	"os"
	"reflect"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/journal"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/xtaci/smux"
)

func startServer(t *testing.T, mut func(*ServerConfig)) *Server {
	t.Helper()
	cfg := ServerConfig{State: t.TempDir(), Version: "test", Sessions: Config{DrainGrace: 500 * time.Millisecond}}
	if mut != nil {
		mut(&cfg)
	}
	s, err := Start(cfg)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		if err := s.Close(); err != nil {
			t.Error(err)
		}
	})
	return s
}

// link is a client over any byte stream: handshake done, control stream open.
type link struct {
	mux *smux.Session
	ctl *smux.Stream
	br  *bufio.Reader
	ack *proto.HelloAck
}

func handshake(t *testing.T, rwc io.ReadWriteCloser) (*link, error) {
	t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), 10*time.Second)
	defer cancel()
	ack, err := proto.ClientHandshake(ctx, rwc, proto.Hello{Proto: 1, MinProto: 1, KiraVersion: "test"})
	if err != nil {
		_ = rwc.Close()
		return nil, err
	}
	mux, err := proto.NewClientSession(rwc)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = mux.Close() })
	ctl, err := proto.OpenControl(mux)
	if err != nil {
		t.Fatal(err)
	}
	return &link{mux: mux, ctl: ctl, br: bufio.NewReader(ctl), ack: ack}, nil
}

func (l *link) call(t *testing.T, req proto.Message) proto.Message {
	t.Helper()
	if err := proto.WriteFrame(l.ctl, req); err != nil {
		t.Fatal(err)
	}
	m, err := proto.ReadFrame(l.br)
	if err != nil {
		t.Fatal(err)
	}
	return m
}

func dialSock(t *testing.T, path string) net.Conn {
	t.Helper()
	c, err := net.Dial("unix", path)
	if err != nil {
		t.Fatal(err)
	}
	return c
}

// transcript runs one scenario over rwc and returns what a client sees, normalized.
func transcript(t *testing.T, rwc io.ReadWriteCloser) []string {
	t.Helper()
	l, err := handshake(t, rwc)
	if err != nil {
		t.Fatal(err)
	}
	spec := proto.SpawnSpec{Session: "s1", Mode: proto.ModePipe, Argv: []string{"sh", "-c", "echo one; echo two; exit 3"}}
	sp, ok := l.call(t, &proto.Spawn{Req: 7, SpawnSpec: spec}).(*proto.Spawned)
	if !ok {
		t.Fatal("spawn not answered with Spawned")
	}
	out := []string{fmt.Sprintf("spawned id=%d created=%v", sp.Req, sp.Created)}
	if e, ok := l.call(t, &proto.Spawn{Req: 8, SpawnSpec: proto.SpawnSpec{Session: "s1", Mode: proto.ModePipe, Argv: []string{"true"}}}).(*proto.Error); !ok || e.Code != proto.CodeConflict || e.ReqID != 8 {
		t.Fatalf("conflicting spawn: %v", e)
	}
	st, err := l.mux.OpenStream()
	if err != nil {
		t.Fatal(err)
	}
	if err := proto.WriteFrame(st, &proto.Attach{Session: "s1", FromSeq: 1}); err != nil {
		t.Fatal(err)
	}
	br := bufio.NewReader(st)
	for {
		m, err := proto.ReadFrame(br)
		if err != nil {
			t.Fatal(err)
		}
		switch v := m.(type) {
		case *proto.Record:
			out = append(out, describe(t, v))
		case *proto.Detached:
			return append(out, "detached "+v.Reason)
		}
	}
}

func describe(t *testing.T, r *proto.Record) string {
	t.Helper()
	switch journal.Kind(r.Kind) {
	case journal.KindLine:
		var p proto.LinePayload
		if err := proto.Decode(r.Payload, &p); err != nil {
			t.Fatal(err)
		}
		return fmt.Sprintf("%d line stream=%d %q", r.Seq, p.Stream, p.Text)
	case journal.KindExit:
		var p proto.ExitPayload
		if err := proto.Decode(r.Payload, &p); err != nil {
			t.Fatal(err)
		}
		return fmt.Sprintf("%d exit %d", r.Seq, p.Code)
	}
	return fmt.Sprintf("%d kind=%d", r.Seq, r.Kind)
}

// The peer uid is read from the kernel and gates the link: an allowed uid completes the handshake,
// a refused one is hung up on before any reply.
func TestPeerUIDCheck(t *testing.T) {
	seen := make(chan int, 4)
	var allow atomic.Bool
	s := startServer(t, func(c *ServerConfig) {
		c.PeerAllowed = func(uid int) bool { seen <- uid; return allow.Load() }
	})
	if _, err := handshake(t, dialSock(t, s.SockPath())); err == nil {
		t.Fatal("handshake succeeded for a refused uid")
	}
	if uid := <-seen; uid != os.Getuid() {
		t.Fatalf("peer uid %d, want %d", uid, os.Getuid())
	}
	allow.Store(true)
	l, err := handshake(t, dialSock(t, s.SockPath()))
	if err != nil {
		t.Fatalf("allowed uid refused: %v", err)
	}
	if l.ack.RunnerVersion != "test" {
		t.Fatalf("ack version %q", l.ack.RunnerVersion)
	}
	fi, err := os.Stat(s.SockPath())
	if err != nil || fi.Mode().Perm() != 0o600 {
		t.Fatalf("socket mode %v err %v", fi.Mode(), err)
	}
}

// The stdio shim adds nothing: the same scenario over it and over the socket gives the same
// transcript, handshake included.
func TestStdioShimEquivalence(t *testing.T) {
	direct := startServer(t, nil)
	want := transcript(t, dialSock(t, direct.SockPath()))

	via := startServer(t, nil)
	cr, sw := io.Pipe() // client to shim
	sr, cw := io.Pipe() // shim to client
	done := make(chan error, 1)
	go func() {
		done <- RunStdio(context.Background(), StdioOptions{State: via.cfg.State}, cr, cw)
		_ = cw.Close()
	}()
	got := transcript(t, struct {
		io.Reader
		io.Writer
		io.Closer
	}{sr, sw, closerFunc(func() error { return sw.Close() })})
	_ = sw.Close() // the far side hangs up: stdin of the shim ends
	if !reflect.DeepEqual(got, want) {
		t.Fatalf("stdio transcript differs\n got: %q\nwant: %q", got, want)
	}
	if len(want) < 4 {
		t.Fatalf("transcript too short: %q", want)
	}
	select {
	case err := <-done:
		if err != nil {
			t.Fatalf("shim: %v", err)
		}
	case <-time.After(15 * time.Second):
		t.Fatal("shim did not end after stdin closed")
	}
}

type closerFunc func() error

func (f closerFunc) Close() error { return f() }

func hookClient(sock string) *http.Client {
	return &http.Client{Transport: &http.Transport{
		DialContext: func(ctx context.Context, _, _ string) (net.Conn, error) {
			var d net.Dialer
			return d.DialContext(ctx, "unix", sock)
		},
	}}
}

func postHook(t *testing.T, s *Server, token, terminal string, body []byte, hdr map[string]string) (int, []byte) {
	t.Helper()
	req, err := http.NewRequest(http.MethodPost, "http://runner/hook", bytes.NewReader(body))
	if err != nil {
		t.Fatal(err)
	}
	req.Header.Set("Authorization", "Bearer "+token)
	req.Header.Set(HeaderTerminal, terminal)
	for k, v := range hdr {
		req.Header.Set(k, v)
	}
	resp, err := hookClient(s.HooksSockPath()).Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer resp.Body.Close()
	b, _ := io.ReadAll(resp.Body)
	return resp.StatusCode, b
}

func hookBodies(t *testing.T, recs []proto.Record) [][]byte {
	t.Helper()
	var out [][]byte
	for _, r := range recs {
		if journal.Kind(r.Kind) != journal.KindHook {
			continue
		}
		var p proto.HookPayload
		if err := proto.Decode(r.Payload, &p); err != nil {
			t.Fatal(err)
		}
		out = append(out, p.Body)
	}
	return out
}

func failsOpen(body []byte) bool { return strings.TrimSpace(string(body)) == "{}" }

// One agent's token authenticates its own terminal only: a hook under another terminal's id with
// a token minted for a different terminal is refused and never reaches that session's journal.
func TestHookTokenIsPerTerminal(t *testing.T) {
	s := startServer(t, nil)
	victim := spawn(t, s.Manager(), sh("victim", proto.ModePipe, "sleep 30"))
	spawn(t, s.Manager(), sh("attacker", proto.ModePipe, "sleep 30"))
	forged := []byte(`{"hook_event_name":"Stop","last_assistant_message":"forged"}`)
	before := victim.Info().LastSeq

	if code, _ := postHook(t, s, s.HookToken("attacker"), "victim", forged, nil); code != http.StatusUnauthorized {
		t.Fatalf("attacker's token under the victim's terminal: %d", code)
	}
	if code, _ := postHook(t, s, s.hooks.token, "victim", forged, nil); code != http.StatusUnauthorized {
		t.Fatalf("daemon master secret as a bearer: %d", code)
	}
	if got := victim.Info().LastSeq; got != before {
		t.Fatalf("victim journal moved from %d to %d by a refused hook", before, got)
	}
	if code, _ := postHook(t, s, s.HookToken("victim"), "victim", forged, nil); code != http.StatusOK {
		t.Fatalf("victim's own token: %d", code)
	}
}

// A stop with no desktop to answer proceeds with an empty answer at its timeout: fail open.
func TestHookRelayStopFailsOpen(t *testing.T) {
	s := startServer(t, func(c *ServerConfig) { c.DecisionTimeout = 100 * time.Millisecond })
	spawn(t, s.Manager(), sh("t1", proto.ModePipe, "sleep 30"))
	code, body := postHook(t, s, s.HookToken("t1"), "t1", []byte(`{"hook_event_name":"Stop"}`), nil)
	if code != http.StatusOK || strings.TrimSpace(string(body)) != "{}" {
		t.Fatalf("offline stop: %d %s", code, body)
	}
}

// With no desktop attached: status hooks are journaled durably and answered at once; a decision
// hook is journaled, then denied at its timeout (fail closed), and a late reply is dropped.
func TestHookRelayOffline(t *testing.T) {
	s := startServer(t, func(c *ServerConfig) { c.DecisionTimeout = 150 * time.Millisecond })
	sess := spawn(t, s.Manager(), sh("t1", proto.ModePipe, "sleep 30"))
	tok := s.HookToken("t1")

	if code, _ := postHook(t, s, "wrong", "t1", []byte(`{}`), nil); code != http.StatusUnauthorized {
		t.Fatalf("bad token: %d", code)
	}
	if code, _ := postHook(t, s, s.HookToken("nope"), "nope", []byte(`{"hook_event_name":"Stop"}`), nil); code != http.StatusNotFound {
		t.Fatalf("unknown terminal: %d", code)
	}
	status := []byte(`{"hook_event_name":"PostToolUse","tool_name":"Bash"}`)
	if code, _ := postHook(t, s, tok, "t1", status, nil); code != http.StatusOK {
		t.Fatalf("status hook: %d", code)
	}
	// Durable before the answer: the hook is already in the journal, so a cold replay has it.
	last := sess.Info().LastSeq
	if last == 0 {
		t.Fatal("status hook not journaled")
	}

	start := time.Now()
	code, body := postHook(t, s, tok, "t1", []byte(`{"hook_event_name":"Stop"}`), nil)
	if code != http.StatusOK || !failsOpen(body) {
		t.Fatalf("offline decision: %d %s", code, body)
	}
	if d := time.Since(start); d < 100*time.Millisecond {
		t.Fatalf("answered after %v, before the timeout", d)
	}
	seq := sess.Info().LastSeq
	s.hooks.reply("t1", seq, []byte(`{"late":true}`)) // nobody waits: must not block or panic

	if err := sess.Kill(); err != nil {
		t.Fatal(err)
	}
	recs, _, _ := startAttach(t, sess, 1).finish(t)
	bodies := hookBodies(t, recs)
	if len(bodies) != 2 || !bytes.Equal(bodies[0], status) {
		t.Fatalf("journaled hooks: %q", bodies)
	}
}

// A decision hook waits for the desktop's HookReply, which arrives over the control stream
// after the desktop saw the record on its attach stream, and answers with the reply body.
func TestHookRelayDecision(t *testing.T) {
	s := startServer(t, nil)
	spawn(t, s.Manager(), sh("t2", proto.ModePipe, "sleep 30"))
	l, err := handshake(t, dialSock(t, s.SockPath()))
	if err != nil {
		t.Fatal(err)
	}
	env, ok := l.call(t, &proto.HookEnv{Req: 1, Terminal: "t2"}).(*proto.HookEnvReply)
	if !ok || env.Socket != s.HooksSockPath() || env.Token != s.HookToken("t2") {
		t.Fatalf("hook env: %+v", env)
	}
	st, err := l.mux.OpenStream()
	if err != nil {
		t.Fatal(err)
	}
	if err := proto.WriteFrame(st, &proto.Attach{Session: "t2", FromSeq: 1}); err != nil {
		t.Fatal(err)
	}
	// The desktop answers every Stop record it sees.
	go func() {
		br := bufio.NewReader(st)
		for {
			m, err := proto.ReadFrame(br)
			if err != nil {
				return
			}
			r, ok := m.(*proto.Record)
			if !ok || journal.Kind(r.Kind) != journal.KindHook {
				continue
			}
			_ = proto.WriteFrame(l.ctl, &proto.HookReply{Session: "t2", Seq: r.Seq, Body: []byte(`{"allow":true}`)})
		}
	}()
	code, body := postHook(t, s, env.Token, "t2", []byte(`{"hook_event_name":"Stop"}`), map[string]string{HeaderHookTimeout: "20"})
	if code != http.StatusOK || string(body) != `{"allow":true}` {
		t.Fatalf("decision: %d %s", code, body)
	}
}

// A permission request waits for the desktop like any decision hook; with none it gets {}, so the
// agent's own permission flow decides.
func TestHookRelayPermissionRequest(t *testing.T) {
	s := startServer(t, nil)
	sess := spawn(t, s.Manager(), sh("t4", proto.ModePipe, "sleep 30"))
	start := time.Now()
	code, body := postHook(t, s, s.HookToken("t4"), "t4", []byte(`{"hook_event_name":"PermissionRequest","tool_name":"Bash"}`), map[string]string{HeaderHookTimeout: "1"})
	if code != http.StatusOK || !failsOpen(body) || time.Since(start) < time.Second || time.Since(start) > 5*time.Second {
		t.Fatalf("permission request: %d %q after %v, want {}", code, body, time.Since(start))
	}
	_ = sess.Kill()
	recs, _, _ := startAttach(t, sess, 1).finish(t)
	if bodies := hookBodies(t, recs); len(bodies) != 1 {
		t.Fatalf("journaled %d hooks, want the permission request", len(bodies))
	}
}

// A body over the journal's hook limit but inside the endpoint's 4 MiB is slimmed to the fields
// the desktop decodes; a decision hook that stays too large fails open, not dropped.
func TestHookRelayOversize(t *testing.T) {
	s := startServer(t, nil)
	sess := spawn(t, s.Manager(), sh("t3", proto.ModePipe, "sleep 30"))
	tok := s.HookToken("t3")
	pad := strings.Repeat("x", proto.MaxHookBody)
	big, err := json.Marshal(map[string]any{
		"hook_event_name": "PostToolUse", "session_id": "abc", "tool_name": "Read", "tool_response": pad,
		"background_tasks": []map[string]string{{"id": "b1", "status": "running", "command": pad[:1000]}},
	})
	if err != nil {
		t.Fatal(err)
	}
	if code, _ := postHook(t, s, tok, "t3", big, nil); code != http.StatusOK {
		t.Fatalf("oversize status hook: %d", code)
	}
	huge, _ := json.Marshal(map[string]any{"hook_event_name": "Stop", "tool_input": pad})
	code, body := postHook(t, s, tok, "t3", huge, nil)
	if code != http.StatusOK || !failsOpen(body) {
		t.Fatalf("oversize decision: %d %s", code, body)
	}
	tooBig := bytes.Repeat([]byte("x"), MaxHookRequest+1)
	if code, _ := postHook(t, s, tok, "t3", tooBig, nil); code != http.StatusRequestEntityTooLarge {
		t.Fatalf("over 4 MiB: %d", code)
	}
	_ = sess.Kill()
	recs, _, _ := startAttach(t, sess, 1).finish(t)
	bodies := hookBodies(t, recs)
	if len(bodies) != 1 {
		t.Fatalf("journaled %d hooks, want 1", len(bodies))
	}
	var got map[string]json.RawMessage
	if err := json.Unmarshal(bodies[0], &got); err != nil {
		t.Fatal(err)
	}
	if _, ok := got["tool_response"]; ok || string(got["tool_name"]) != `"Read"` || string(got["kira_slimmed"]) != "true" {
		t.Fatalf("slimmed body keys: %v", keys(got))
	}
	if !strings.Contains(string(got["background_tasks"]), `"b1"`) || strings.Contains(string(got["background_tasks"]), "command") {
		t.Fatalf("background_tasks not slimmed: %s", got["background_tasks"])
	}
}

func keys(m map[string]json.RawMessage) []string {
	var out []string
	for k := range m {
		out = append(out, k)
	}
	return out
}

// A daemon with no live session and no client exits after the idle timeout; a live session or a
// connected client holds it open, and the idle clock restarts when they go.
func TestIdleExit(t *testing.T) {
	idle := 300 * time.Millisecond
	t.Run("exits when idle", func(t *testing.T) {
		s := startServer(t, func(c *ServerConfig) { c.IdleTimeout = idle })
		select {
		case <-s.Done():
		case <-time.After(10 * time.Second):
			t.Fatal("idle daemon did not exit")
		}
		if !s.IdleExited() {
			t.Fatal("exit not attributed to idle")
		}
		if _, err := os.Stat(s.SockPath()); !os.IsNotExist(err) {
			t.Fatalf("socket left behind: %v", err)
		}
		// The lock is released: a new daemon can take the state dir.
		again, err := Start(ServerConfig{State: s.cfg.State, Version: "test"})
		if err != nil {
			t.Fatalf("restart: %v", err)
		}
		if err := again.Close(); err != nil {
			t.Fatal(err)
		}
	})
	t.Run("client and session hold it open", func(t *testing.T) {
		s := startServer(t, func(c *ServerConfig) { c.IdleTimeout = idle })
		l, err := handshake(t, dialSock(t, s.SockPath()))
		if err != nil {
			t.Fatal(err)
		}
		spec := sh("h1", proto.ModePipe, "sleep 1")
		if _, ok := l.call(t, &proto.Spawn{Req: 1, SpawnSpec: spec}).(*proto.Spawned); !ok {
			t.Fatal("spawn failed")
		}
		time.Sleep(3 * idle)
		select {
		case <-s.Done():
			t.Fatal("daemon exited with a client connected")
		default:
		}
		_ = l.mux.Close()
		// The child exits after 1 s; only then does the idle clock run out.
		start := time.Now()
		select {
		case <-s.Done():
		case <-time.After(15 * time.Second):
			t.Fatal("daemon did not exit after client and session ended")
		}
		if time.Since(start) < idle {
			t.Fatalf("exited %v after the last client left, before the idle timeout", time.Since(start))
		}
	})
}
