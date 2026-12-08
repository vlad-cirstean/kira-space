package runnertest

import (
	"context"
	"errors"
	"fmt"
	"regexp"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/journal"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// The model test drives the real daemon (in process) and a plain-slices reference model with the
// same operations, decoded from the fuzzer's bytes, and after each operation checks that the
// desktop's view equals the model.
//
// A pipe session runs `cat`: each input line comes back as one line record, so the model's
// expectation is the exact ordered list of lines and hooks. A PTY session runs `cat` with echo
// off: output arrives in arbitrary chunks, so the model expects its tokens in order, exactly once
// when no retention gap is in the view, and ending with the newest.
const (
	maxOps      = 48
	maxSessions = 4
)

var ptyToken = regexp.MustCompile(`Ts\dk\d+`)

type modelSession struct {
	id     string
	pty    bool
	want   []string // pipe: "L:<line>" and "H:<hook body>" in journal order; pty: tokens
	next   int      // next token number
	exited bool
	view   *Ledger // the primary desktop view, kept across detach and client restarts
	open   *client.Session
}

type modelRun struct {
	t     *testing.T
	state string
	srv   *daemon.Server
	ft    *Transport
	c     *client.Client
	store *MemStore
	hooks *Hooks
	sess  []*modelSession
}

func (m *modelRun) startDaemon() {
	m.srv = InProcess(m.t, m.state, func(c *daemon.ServerConfig) {
		c.Sessions.Journal.SegmentSize, c.Sessions.Journal.OutputRetain = 1024, 2048
		c.Sessions.DrainGrace = 200 * time.Millisecond
	})
	if m.hooks != nil {
		m.hooks.Close()
	}
	m.hooks = NewHooks(m.srv.HooksSockPath(), m.srv.HookToken())
}

// linked waits for the primary client's link: input never queues while it is down.
func (m *modelRun) linked() {
	m.t.Helper()
	ctx, cancel := context.WithTimeout(m.t.Context(), 15*time.Second)
	defer cancel()
	if _, err := m.c.Wait(ctx); err != nil {
		m.t.Fatalf("link: %v", err)
	}
}

func (m *modelRun) startClient() {
	m.c = NewClient(m.t, m.ft, m.store, nil)
	m.linked()
	for _, s := range m.sess {
		if s.open != nil {
			m.attach(s)
		}
	}
}

func (m *modelRun) attach(s *modelSession) {
	s.open = reopen(m.t, m.c, s.id, s.view)
}

// reopen opens id again after a superseded session: the client drops the old one from its table
// a moment after the session reports done.
func reopen(t testing.TB, c *client.Client, id string, h client.Handler) *client.Session {
	t.Helper()
	for {
		ns, err := c.Open(id, h)
		if errors.Is(err, client.ErrOpen) {
			time.Sleep(time.Millisecond)
			continue
		}
		if err != nil {
			t.Fatal(err)
		}
		return ns
	}
}

// revive reopens the primary view when a stale attach (one a closed temporary client sent before
// it closed, still in flight) superseded it. The seq store resumes it where it stopped.
func (m *modelRun) revive(s *modelSession) {
	if s.open != nil && done(s.open) && errors.Is(s.open.Err(), client.ErrSuperseded) {
		s.open = reopen(m.t, m.c, s.id, s.view)
	}
}

func (s *modelSession) info(m *modelRun) proto.SessionInfo {
	d, ok := m.srv.Manager().Session(s.id)
	if !ok {
		m.t.Fatalf("daemon lost session %s", s.id)
	}
	return d.Info()
}

// items is what a ledger holds, in the model's terms.
func items(l *Ledger, pty bool) []string {
	var out []string
	if pty {
		return ptyToken.FindAllString(l.Output(), -1)
	}
	for _, e := range l.Entries() {
		switch e.Kind {
		case journal.KindLine:
			out = append(out, "L:"+e.Text)
		case journal.KindHook:
			out = append(out, "H:"+e.Text)
		}
	}
	return out
}

// matches reports why got differs from the model's want, or "".
func matches(s *modelSession, l *Ledger) string {
	got := items(l, s.pty)
	if !s.pty {
		if strings.Join(got, "\n") != strings.Join(s.want, "\n") {
			return fmt.Sprintf("view %q, model %q", got, s.want)
		}
		return ""
	}
	if len(l.Gaps()) == 0 {
		if strings.Join(got, ",") != strings.Join(s.want, ",") {
			return fmt.Sprintf("pty view %q, model %q", got, s.want)
		}
		return ""
	}
	if i := subsequenceMiss(got, s.want); i >= 0 || (len(got) > 0 && len(s.want) > 0 && got[len(got)-1] != s.want[len(s.want)-1]) {
		return fmt.Sprintf("gapped pty view %q is not an in-order, newest-ending part of model %q", got, s.want)
	}
	return ""
}

// converge waits until the view equals the model.
func (m *modelRun) converge(s *modelSession, l *Ledger, tick func()) {
	m.t.Helper()
	deadline := time.Now().Add(15 * time.Second)
	for {
		m.revive(s)
		tick()
		why := matches(s, l)
		if why == "" {
			break
		}
		if time.Now().After(deadline) {
			m.t.Fatalf("session %s did not converge: %s", s.id, why)
		}
		time.Sleep(2 * time.Millisecond)
	}
	if why := l.Check(false); why != "" {
		m.t.Fatalf("session %s: %s", s.id, why)
	}
}

func (m *modelRun) pick(arg byte, live bool) *modelSession {
	var pool []*modelSession
	for _, s := range m.sess {
		if !live || !s.exited {
			pool = append(pool, s)
		}
	}
	if len(pool) == 0 {
		return nil
	}
	return pool[int(arg)%len(pool)]
}

func (m *modelRun) spawn(arg byte) {
	if len(m.sess) >= maxSessions {
		return
	}
	s := &modelSession{id: fmt.Sprintf("s%d", len(m.sess)), pty: arg&1 == 1, view: &Ledger{}}
	spec := proto.SpawnSpec{Session: s.id, Mode: proto.ModePipe, Argv: []string{"cat"}}
	if s.pty {
		spec = proto.SpawnSpec{Session: s.id, Mode: proto.ModePTY, Cols: 80, Rows: 24, Argv: []string{"sh", "-c", "stty -echo; echo READY; exec cat"}}
	}
	if _, err := m.c.Start(m.t.Context(), spec); err != nil {
		m.t.Fatalf("start %s: %v", s.id, err)
	}
	m.sess = append(m.sess, s)
	m.attach(s)
	if s.pty {
		WaitFor(m.t, 15*time.Second, "READY", func() bool { return s.view.Saw("READY") })
	}
}

// output writes n tokens to a session. Pipe lines are awaited in the daemon's journal; a PTY needs
// its view open, since only the view shows when its chunks arrived.
func (m *modelRun) output(s *modelSession, n int, pad bool) {
	if s == nil || s.exited || (s.pty && s.open == nil) {
		return
	}
	before := s.info(m).LastSeq
	var in strings.Builder
	for range n {
		tok := fmt.Sprintf("T%sk%d", s.id, s.next)
		s.next++
		line := tok
		if pad {
			line += strings.Repeat("-", 90)
		}
		in.WriteString(line + "\n")
		s.want = append(s.want, map[bool]string{false: "L:" + tok, true: tok}[s.pty])
		if !s.pty && pad {
			s.want[len(s.want)-1] = "L:" + line
		}
	}
	if s.open == nil { // a detached view: the input goes through a short-lived client
		tmp := NewClient(m.t, Unix(m.state), &MemStore{}, nil)
		ts, err := tmp.Open(s.id, &Ledger{})
		if err != nil {
			m.t.Fatal(err)
		}
		defer ts.Close()
		WaitFor(m.t, 10*time.Second, "input link", func() bool { return ts.Input(nil) == nil })
		if err := ts.Input([]byte(in.String())); err != nil {
			m.t.Fatal(err)
		}
	} else if err := s.open.Input([]byte(in.String())); err != nil {
		m.t.Fatal(err)
	}
	if !s.pty {
		WaitFor(m.t, 10*time.Second, "lines in the journal", func() bool { return s.info(m).LastSeq >= before+uint64(n) })
	}
}

// hook posts one hook into a pipe session.
func (m *modelRun) hook(s *modelSession) {
	if s == nil || s.exited || s.pty {
		return
	}
	body := HookBody(s.id, len(s.want))
	if err := m.hooks.Post(s.id, body); err != nil {
		m.t.Fatalf("hook: %v", err)
	}
	s.want = append(s.want, "H:"+body)
}

func (m *modelRun) finish(s *modelSession) {
	if s == nil || s.exited || (s.pty && s.open == nil) {
		return
	}
	eof := []byte{0x04}
	if !s.pty {
		eof = nil
	}
	if s.open != nil {
		var err error
		if s.pty {
			err = s.open.Input(eof)
		} else {
			err = s.open.CloseInput()
		}
		if err != nil {
			m.t.Fatal(err)
		}
		WaitFor(m.t, 15*time.Second, "exit applied to "+s.id, func() bool { m.revive(s); return len(s.view.Exits()) == 1 })
	} else {
		d, _ := m.srv.Manager().Session(s.id)
		if err := d.CloseInput(); err != nil {
			m.t.Fatal(err)
		}
		WaitFor(m.t, 15*time.Second, "exit", func() bool { return !s.info(m).Running })
	}
	s.exited = true
}

// replay opens a fresh desktop from seq from and checks it against the model (the full journal
// view) or against the primary view's own record list past from.
func (m *modelRun) replay(s *modelSession, from uint64) {
	m.t.Helper()
	if s.open != nil { // a second attach would supersede the primary view
		s.open.Close()
		s.open = nil
		defer m.attach(s)
	}
	c := NewClient(m.t, Unix(m.state), &MemStore{seqs: map[string]uint64{s.id: from}}, nil)
	defer c.Close()
	led := &Ledger{}
	rs, err := c.Open(s.id, led)
	if err != nil {
		m.t.Fatal(err)
	}
	defer func() { rs.Close() }()
	// A stale attach from a closed client can supersede the replay view; the seq store resumes it.
	revive := func() {
		if done(rs) && errors.Is(rs.Err(), client.ErrSuperseded) {
			rs = reopen(m.t, c, s.id, led)
		}
	}
	WaitFor(m.t, 15*time.Second, "replay to catch up", func() bool {
		revive()
		n := s.info(m).LastSeq
		es := led.Entries()
		return (len(es) > 0 && es[len(es)-1].Seq >= n) || done(rs) || (n <= from)
	})
	if from == 0 {
		m.converge(s, led, revive)
		return
	}
	if s.pty {
		return
	}
	// Close the replay client first: a second attach supersedes the first, and a replay attach
	// still in flight would otherwise supersede the truth view.
	c.Close()
	got := led.Entries()
	truth := &Ledger{}
	c2 := NewClient(m.t, Unix(m.state), &MemStore{}, nil)
	defer c2.Close()
	// A replay attach still in flight can supersede the truth view once; reopen until one holds.
	// The truth ledger and c2's seq store carry on, so the reopen resumes where it stopped.
	var ts *client.Session
	defer func() {
		if ts != nil {
			ts.Close()
		}
	}()
	WaitFor(m.t, 15*time.Second, "truth to catch up", func() bool {
		if ts == nil || (done(ts) && errors.Is(ts.Err(), client.ErrSuperseded)) {
			if ts != nil {
				ts.Close()
			}
			ts = reopen(m.t, c2, s.id, truth)
		}
		es := truth.Entries()
		return len(es) > 0 && es[len(es)-1].Seq >= s.info(m).LastSeq
	})
	var past []Entry
	for _, e := range truth.Entries() {
		if e.Seq > from {
			past = append(past, e)
		}
	}
	if len(got) != len(past) {
		m.t.Fatalf("replay from %d has %d records, journal has %d past it", from, len(got), len(past))
	}
	for i := range got {
		if got[i].Seq != past[i].Seq || got[i].Text != past[i].Text {
			m.t.Fatalf("replay from %d record %d is seq %d %q, journal has seq %d %q", from, i, got[i].Seq, got[i].Text, past[i].Seq, past[i].Text)
		}
	}
}

func (m *modelRun) restartDaemon() {
	m.c.Close()
	if err := m.srv.Close(); err != nil {
		m.t.Fatal(err)
	}
	m.startDaemon()
	m.startClient()
	for _, s := range m.sess {
		s.exited = true // a running child does not survive its daemon: exit{lost} or the real exit
	}
}

func (m *modelRun) step(op, arg byte) {
	switch op % 11 {
	case 0:
		m.spawn(arg)
	case 1:
		m.output(m.pick(arg, true), 1+int(arg)%4, false)
	case 2:
		m.hook(m.pick(arg, true))
	case 3:
		if s := m.pick(arg, false); s != nil && s.open != nil {
			s.open.Close()
			s.open = nil
		}
	case 4:
		if s := m.pick(arg, false); s != nil && s.open == nil {
			m.attach(s)
		}
	case 5:
		if s := m.pick(arg, false); s != nil {
			last := s.info(m).LastSeq
			from := uint64(0)
			if arg > 0 && last > 0 {
				from = uint64(arg) % (last + 1)
			}
			m.replay(s, from)
		}
	case 6:
		before := m.ft.Dials()
		m.ft.CutLast()
		WaitFor(m.t, 10*time.Second, "redial", func() bool { st, _ := m.c.State(); return m.ft.Dials() > before && st == client.StateConnected })
	case 7:
		m.c.Close()
		m.startClient()
	case 8:
		m.restartDaemon()
	case 9:
		m.output(m.pick(arg, true), 12, true)
	case 10:
		m.finish(m.pick(arg, true))
	}
}

// runModel applies the ops in data and checks the views after each one.
func runModel(t *testing.T, data []byte) {
	Leaks(t)
	m := &modelRun{t: t, state: t.TempDir(), store: &MemStore{}}
	m.startDaemon()
	t.Cleanup(func() { m.hooks.Close() })
	m.ft = &Transport{Inner: Unix(m.state)}
	m.startClient()
	for i := 0; i+1 < len(data) && i/2 < maxOps; i += 2 {
		m.step(data[i], data[i+1])
		for _, s := range m.sess {
			if s.open != nil {
				m.converge(s, s.view, func() {})
			}
		}
	}
	for _, s := range m.sess { // every session, from seq 1, against the model
		m.replay(s, 0)
	}
}

// FuzzSessionModel's input is op, arg byte pairs (see modelRun.step). The checked-in corpus under
// testdata/fuzz/FuzzSessionModel covers each op and the interleavings that matter; CI runs it as
// ordinary tests, and `go test -fuzz FuzzSessionModel` explores further.
func FuzzSessionModel(f *testing.F) { f.Fuzz(runModel) }
