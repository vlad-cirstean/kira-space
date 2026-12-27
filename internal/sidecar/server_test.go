package sidecar_test

import (
	"bufio"
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"os"
	"reflect"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/sidecar"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

type Probe struct {
	cancelled atomic.Int32
	big       int
}

func (p *Probe) Echo(s string, n int) (string, error) { return fmt.Sprintf("%s:%d", s, n), nil }
func (p *Probe) Nothing()                             {}
func (p *Probe) Fail() error                          { return errors.New("broke") }
func (p *Probe) Reject(string) error                  { return errors.New("broke") }
func (p *Probe) Boom() (int, error)                   { panic("boom") }
func (p *Probe) Big() string                          { return strings.Repeat("x", p.big) }
func (p *Probe) Wait(ctx context.Context) error {
	<-ctx.Done()
	p.cancelled.Add(1)
	return ctx.Err()
}
func (p *Probe) Take(v struct {
	Name string `json:"name"`
}) string {
	return v.Name
}
func (p *Probe) ServiceShutdown() error { return nil }

// shellEnd is the Rust side of the pipe: it reads whole messages.
type shellEnd struct {
	t       *testing.T
	w       io.WriteCloser
	r       *bufio.Reader
	partial map[[2]uint64][]byte
}

type got struct {
	lane sidecar.Lane
	id   uint64
	body []byte
}

type control struct {
	T      string          `json:"t"`
	Value  json.RawMessage `json:"value"`
	Error  struct{ Code, Message string }
	Method string          `json:"method"`
	Args   json.RawMessage `json:"args"`
}

func start(t *testing.T, h func(*sidecar.Server) sidecar.Handlers) (*shellEnd, *sidecar.Server) {
	t.Helper()
	inR, inW := io.Pipe()
	outR, outW := io.Pipe()
	srv := sidecar.NewServer(sidecar.Options{In: inR, Out: outW, Schema: "s", Version: "v"})
	srv.Start()
	srv.Serve(h(srv))
	sh := &shellEnd{t: t, w: inW, r: bufio.NewReader(outR), partial: map[[2]uint64][]byte{}}
	t.Cleanup(func() {
		_ = inW.Close()
		_ = outR.Close()
		srv.Close()
	})
	sh.send(sidecar.LaneControl, 0, `{"t":"hello","protocol":1,"schema":"s","app":"v"}`)
	if m := sh.next(); !strings.Contains(string(m.body), `"hello"`) {
		t.Fatalf("first message %s, want hello", m.body)
	}
	return sh, srv
}

func probeHandlers(t *testing.T, p *Probe) func(*sidecar.Server) sidecar.Handlers {
	return func(*sidecar.Server) sidecar.Handlers {
		d := sidecar.NewBindings([]any{p})
		return sidecar.Handlers{Bindings: d}
	}
}

func (s *shellEnd) send(lane sidecar.Lane, id uint64, body string) {
	s.t.Helper()
	b, err := sidecar.AppendFrame(nil, sidecar.Frame{Lane: lane, ID: id, Payload: []byte(body)})
	if err != nil {
		s.t.Fatal(err)
	}
	if _, err := s.w.Write(b); err != nil {
		s.t.Fatal(err)
	}
}

func (s *shellEnd) frame() sidecar.Frame {
	s.t.Helper()
	f, err := sidecar.ReadFrame(s.r)
	if err != nil {
		s.t.Fatalf("read frame: %v", err)
	}
	return f
}

func (s *shellEnd) next() got {
	s.t.Helper()
	for {
		f := s.frame()
		key := [2]uint64{uint64(f.Lane), f.ID}
		body := s.partial[key]
		body = append(body, f.Payload...)
		if f.More {
			s.partial[key] = body
			continue
		}
		delete(s.partial, key)
		return got{f.Lane, f.ID, body}
	}
}

func (s *shellEnd) call(id uint64, method, args string) {
	s.t.Helper()
	s.send(sidecar.LaneControl, id, fmt.Sprintf(`{"t":"call","method":%q,"args":%s}`, method, args))
}

func (s *shellEnd) answer(id uint64) control {
	s.t.Helper()
	m := s.next()
	if m.id != id || m.lane != sidecar.LaneControl {
		s.t.Fatalf("got lane %d id %d, want control %d: %.80s", m.lane, m.id, id, m.body)
	}
	var c control
	if err := json.Unmarshal(m.body, &c); err != nil {
		s.t.Fatal(err)
	}
	return c
}

func TestDispatch(t *testing.T) {
	p := &Probe{}
	sh, _ := start(t, probeHandlers(t, p))

	cases := []struct {
		method, args, value, code, message string
	}{
		{method: "Probe.Echo", args: `["a",2]`, value: `"a:2"`},
		{method: "Probe.Nothing", args: `[]`, value: `null`},
		{method: "Probe.Fail", args: `[]`, code: "E_INTERNAL", message: "broke"},
		{method: "Probe.Boom", args: `[]`, code: "E_INTERNAL", message: "boom"},
		{method: "Probe.Echo", args: `["a"]`, code: "E_BAD_REQUEST", message: "expects 2 arguments"},
		{method: "Probe.Echo", args: `["a","b"]`, code: "E_BAD_REQUEST", message: "argument #1"},
		{method: "Probe.ServiceShutdown", args: `[]`, code: "E_UNKNOWN_METHOD"},
		{method: "Probe.Missing", args: `[]`, code: "E_UNKNOWN_METHOD"},
	}
	for i, c := range cases {
		id := uint64(i + 1)
		sh.call(id, c.method, c.args)
		a := sh.answer(id)
		if c.code == "" {
			if a.T != "result" || string(a.Value) != c.value {
				t.Errorf("%s %s: %s %s, want result %s", c.method, c.args, a.T, a.Value, c.value)
			}
			continue
		}
		if a.T != "error" || a.Error.Code != c.code || !strings.Contains(a.Error.Message, c.message) {
			t.Errorf("%s %s: %s %+v, want %s %q", c.method, c.args, a.T, a.Error, c.code, c.message)
		}
	}

	sh.call(50, "Probe.Wait", `[]`)
	sh.send(sidecar.LaneControl, 50, `{"t":"cancel"}`)
	if a := sh.answer(50); a.T != "error" {
		t.Errorf("cancelled call answered %s", a.T)
	}
	if p.cancelled.Load() != 1 {
		t.Error("context not cancelled")
	}
}

// Call arguments hold secrets, so no way a call can fail may put one in the log.
func TestFailedCallsLogNoArgument(t *testing.T) {
	var logged bytes.Buffer
	previous := slog.Default()
	slog.SetDefault(slog.New(slog.NewTextHandler(&logged, &slog.HandlerOptions{Level: slog.LevelDebug})))
	t.Cleanup(func() { slog.SetDefault(previous) })
	sh, _ := start(t, probeHandlers(t, &Probe{}))

	for i, c := range []struct{ method, args string }{
		{"Probe.Reject", `["hunter2"]`},
		{"Probe.Reject", `["hunter2","hunter2"]`},
		{"Probe.Echo", `["a","hunter2"]`},
		{"Probe.Take", `[{"name":"a","secretly":"hunter2"}]`},
		{"Probe.Missing", `["hunter2"]`},
	} {
		id := uint64(i + 1)
		sh.call(id, c.method, c.args)
		if a := sh.answer(id); a.T != "error" || strings.Contains(a.Error.Message, "hunter2") {
			t.Errorf("%s %s: %s %+v, want an error without the argument", c.method, c.args, a.T, a.Error)
		}
	}
	// An answer is written after the call's own logging, so the buffer is settled here.
	if strings.Contains(logged.String(), "hunter2") {
		t.Errorf("an argument reached the log:\n%s", logged.String())
	}
}

// A field Go does not know fails what carried it, on each JSON path of the pipe.
func TestStrictRequests(t *testing.T) {
	states := make(chan string, 4)
	sh, srv := start(t, func(srv *sidecar.Server) sidecar.Handlers {
		h := probeHandlers(t, &Probe{})(srv)
		h.Window = func(state hostcall.WindowState, answer func(any)) {
			states <- state.Key
			answer(nil)
		}
		return h
	})
	refused := func(id uint64, field string) {
		t.Helper()
		if a := sh.answer(id); a.T != "error" || a.Error.Code != "E_BAD_REQUEST" || !strings.Contains(a.Error.Message, field) {
			t.Fatalf("answer %d: %s %+v, want a bad request naming %s", id, a.T, a.Error, field)
		}
	}

	sh.call(1, "Probe.Take", `[{"name":"a","secretly":"hunter2"}]`)
	a := sh.answer(1)
	if a.T != "error" || !strings.Contains(a.Error.Message, "secretly") || strings.Contains(a.Error.Message, "hunter2") {
		t.Fatalf("argument: %s %+v", a.T, a.Error)
	}
	sh.send(sidecar.LaneControl, 2, `{"t":"call","method":"Probe.Nothing","args":[],"extra":1}`)
	refused(2, "extra")
	sh.send(sidecar.LaneControl, 3, `{"t":"window","event":"closing","key":"bad","extra":1}`)
	refused(3, "extra")
	sh.send(sidecar.LaneControl, 4, `{"t":"window","event":"closing","key":"good"}`)
	if a := sh.answer(4); a.T != "result" {
		t.Fatalf("closing report answered %s", a.T)
	}
	if key := <-states; key != "good" {
		t.Fatalf("handler saw %q", key)
	}

	for _, answer := range []string{
		`{"t":"result","value":{"text":"hi","extra":1}}`,
		`{"t":"result","value":{"text":"hi"},"extra":1}`,
		`{"t":"error","error":{"code":"E_UNAVAILABLE","message":"no","extra":1}}`,
	} {
		failed := make(chan error, 1)
		go func() {
			var out struct {
				Text string `json:"text"`
			}
			failed <- srv.Call(context.Background(), "clipboard.text", struct{}{}, &out)
		}()
		sh.send(sidecar.LaneHost, sh.next().id, answer)
		if err := <-failed; err == nil || !strings.Contains(err.Error(), "bad ") {
			t.Fatalf("%s: host call returned %v", answer, err)
		}
	}
}

// A big result goes in chunks and never delays a small call by more than one of them.
func TestPriorityAndChunks(t *testing.T) {
	p := &Probe{big: 8 << 20}
	sh, _ := start(t, probeHandlers(t, p))

	sh.call(1, "Probe.Big", `[]`)
	first := sh.frame()
	if first.ID != 1 || !first.More || len(first.Payload) != sidecar.MaxChunk {
		t.Fatalf("first frame id %d more %v len %d", first.ID, first.More, len(first.Payload))
	}
	// The reader is slow: nothing more is read while the small call is made.
	sh.call(2, "Probe.Echo", `["a",1]`)
	time.Sleep(100 * time.Millisecond)

	body := append([]byte(nil), first.Payload...)
	before := 0
	for {
		f := sh.frame()
		if f.ID == 2 {
			break
		}
		before++
		body = append(body, f.Payload...)
		if !f.More {
			t.Fatal("the big result finished before the small answer")
		}
	}
	// One frame may already sit in the unread pipe write, one more may be picked before the answer
	// is queued.
	if before > 2 {
		t.Errorf("small answer waited for %d chunks", before)
	}
	sh.partial[[2]uint64{uint64(sidecar.LaneControl), 1}] = body
	m := sh.next()
	var c control
	if err := json.Unmarshal(m.body, &c); err != nil || len(c.Value) != p.big+2 {
		t.Fatalf("reassembled %d bytes, err %v", len(c.Value), err)
	}
}

func TestEventsPrecedeTheResultAndCarryTheirTarget(t *testing.T) {
	sh, _ := start(t, func(srv *sidecar.Server) sidecar.Handlers {
		em := &emitting{srv: srv}
		d := sidecar.NewBindings([]any{em})
		return sidecar.Handlers{Bindings: d}
	})
	sh.call(1, "emitting.Run", `[]`)
	want := []string{
		`{"channel":"a","payload":null}`,
		`{"channel":"b","window":"w","payload":{"n":1}}`,
		`{"channel":"c","focused":true,"payload":null}`,
	}
	for i, w := range want {
		m := sh.next()
		if m.lane != sidecar.LaneEvent || m.id != uint64(i+1) || string(m.body) != w {
			t.Fatalf("event %d: lane %d id %d %s, want %s", i, m.lane, m.id, m.body, w)
		}
	}
	sh.answer(1)
}

type emitting struct{ srv *sidecar.Server }

func (e *emitting) Run() {
	em := e.srv.Events()
	em.Emit("a", nil)
	em.EmitTo("w", "b", map[string]int{"n": 1})
	em.EmitFocused("c", nil)
}

func TestHostCall(t *testing.T) {
	sh, srv := start(t, probeHandlers(t, &Probe{}))

	type reply struct {
		text string
		err  error
	}
	call := func(ctx context.Context) <-chan reply {
		ch := make(chan reply, 1)
		go func() {
			var out struct {
				Text string `json:"text"`
			}
			err := srv.Call(ctx, "clipboard.text", struct{}{}, &out)
			ch <- reply{out.Text, err}
		}()
		return ch
	}

	ch := call(context.Background())
	m := sh.next()
	if m.lane != sidecar.LaneHost || string(m.body) != `{"t":"call","method":"clipboard.text","args":{}}` {
		t.Fatalf("host call: lane %d %s", m.lane, m.body)
	}
	sh.send(sidecar.LaneHost, m.id, `{"t":"result","value":{"text":"hi"}}`)
	if r := <-ch; r.err != nil || r.text != "hi" {
		t.Fatalf("reply %+v", r)
	}

	ch = call(context.Background())
	sh.send(sidecar.LaneHost, sh.next().id, `{"t":"error","error":{"code":"E_UNAVAILABLE","message":"no server"}}`)
	if r := <-ch; r.err == nil || !strings.Contains(r.err.Error(), "no server") {
		t.Fatalf("reply %+v", r)
	}

	ctx, cancel := context.WithCancel(context.Background())
	ch = call(ctx)
	id := sh.next().id
	cancel()
	if m := sh.next(); m.id != id || string(m.body) != `{"t":"cancel"}` {
		t.Fatalf("after cancel: %d %s", m.id, m.body)
	}
	<-ch

	ch = call(context.Background())
	sh.next()
	_ = sh.w.Close()
	if r := <-ch; r.err == nil || !strings.Contains(r.err.Error(), "E_UNAVAILABLE") {
		t.Fatalf("reply after the shell left: %+v", r)
	}
	select {
	case <-srv.Done():
	case <-time.After(time.Second):
		t.Fatal("not done on EOF")
	}
	if srv.Err() != nil {
		t.Fatalf("EOF is a clean end, got %v", srv.Err())
	}
}

func TestStreams(t *testing.T) {
	ended := make(chan struct{})
	sh, _ := start(t, func(srv *sidecar.Server) sidecar.Handlers {
		h := probeHandlers(t, &Probe{})(srv)
		h.Streams = map[string]func(sidecar.Stream){"engine": func(st sidecar.Stream) {
			defer close(ended)
			for {
				b, err := st.Receive()
				if err != nil {
					return
				}
				if string(b) == "stop" {
					_ = st.Send([]byte("bye"))
					return
				}
				_ = st.Send(append([]byte("re:"), b...))
			}
		}}
		return h
	})

	sh.send(sidecar.LaneControl, 7, `{"t":"open","stream":"engine"}`)
	sh.send(sidecar.LaneEngine, 7, "ping")
	if m := sh.next(); m.lane != sidecar.LaneEngine || m.id != 7 || string(m.body) != "re:ping" {
		t.Fatalf("echo: lane %d %s", m.lane, m.body)
	}
	sh.send(sidecar.LaneEngine, 7, "stop")
	if m := sh.next(); string(m.body) != "bye" {
		t.Fatalf("last data: %s", m.body)
	}
	// The close follows the data already queued.
	if m := sh.next(); m.lane != sidecar.LaneControl || string(m.body) != `{"t":"close","stream":"engine"}` {
		t.Fatalf("close: lane %d %s", m.lane, m.body)
	}
	<-ended
}

// An engine data frame at the stream's 64 MiB cap crosses in both directions.
func TestLargeEngineFrame(t *testing.T) {
	sh, _ := start(t, func(srv *sidecar.Server) sidecar.Handlers {
		h := probeHandlers(t, &Probe{})(srv)
		h.Streams = map[string]func(sidecar.Stream){"engine": func(st sidecar.Stream) {
			b, err := st.Receive()
			if err == nil {
				err = st.Send(b)
			}
			if err != nil {
				t.Errorf("echo %d bytes: %v", len(b), err)
			}
			_, _ = st.Receive()
		}}
		return h
	})
	sh.send(sidecar.LaneControl, 7, `{"t":"open","stream":"engine"}`)
	want := bytes.Repeat([]byte{'x'}, 48<<20)
	for rest := want; len(rest) > 0; {
		n := min(len(rest), sidecar.MaxChunk)
		b, err := sidecar.AppendFrame(nil, sidecar.Frame{Lane: sidecar.LaneEngine, ID: 7, More: n < len(rest), Payload: rest[:n]})
		if err != nil {
			t.Fatal(err)
		}
		if _, err := sh.w.Write(b); err != nil {
			t.Fatal(err)
		}
		rest = rest[n:]
	}
	if m := sh.next(); m.lane != sidecar.LaneEngine || !bytes.Equal(m.body, want) {
		t.Fatalf("echo: lane %d, %d bytes", m.lane, len(m.body))
	}
}

func TestHandshakeAndBadInput(t *testing.T) {
	cases := map[string][]byte{
		"wrong schema":  frame(t, sidecar.LaneControl, `{"t":"hello","protocol":1,"schema":"other"}`),
		"wrong version": frame(t, sidecar.LaneControl, `{"t":"hello","protocol":2,"schema":"s"}`),
		"no hello":      frame(t, sidecar.LaneControl, `{"t":"quit"}`),
		"cut frame":     {0x10, 0x00},
		"bad lane":      {0x02, 0x09, 0x00},
		"huge length":   {0xff, 0xff, 0xff, 0xff, 0x0f},
	}
	for name, input := range cases {
		srv := sidecar.NewServer(sidecar.Options{In: strings.NewReader(string(input)), Out: io.Discard, Schema: "s", Version: "v"})
		srv.Start()
		<-srv.Done()
		if srv.Err() == nil {
			t.Errorf("%s: accepted", name)
		}
		srv.Close()
	}
}

func frame(t testing.TB, lane sidecar.Lane, body string) []byte {
	t.Helper()
	b, err := sidecar.AppendFrame(nil, sidecar.Frame{Lane: lane, Payload: []byte(body)})
	if err != nil {
		t.Fatal(err)
	}
	return b
}

// A broken output ends the connection as a closed input does.
func TestBrokenOutput(t *testing.T) {
	inR, inW := io.Pipe()
	outR, outW := io.Pipe()
	_ = outR.Close()
	srv := sidecar.NewServer(sidecar.Options{In: inR, Out: outW, Schema: "s", Version: "v"})
	srv.Start()
	select {
	case <-srv.Done():
	case <-time.After(time.Second):
		t.Fatal("not done on a broken pipe")
	}
	_ = inW.Close()
	srv.Close()
}

type closing struct {
	log  *[]string
	name string
}

func (c *closing) ServiceShutdown() error {
	*c.log = append(*c.log, c.name)
	return nil
}

type first struct{ closing }
type second struct{ closing }

func TestShellLeavingTearsDownOnce(t *testing.T) {
	sh, srv := start(t, probeHandlers(t, &Probe{}))
	var log []string
	ended := make(chan error, 1)
	go func() {
		ended <- srv.Run(sidecar.Lifetime{
			Shutdown: func() { log = append(log, "shutdown") },
			Services: []any{&first{closing{&log, "first"}}, &second{closing{&log, "second"}}},
			Exit:     func() error { log = append(log, "exit"); return nil },
		})
	}()
	_ = sh.w.Close()
	select {
	case err := <-ended:
		if err != nil {
			t.Fatal(err)
		}
	case <-time.After(5 * time.Second):
		t.Fatal("did not end")
	}
	if want := "shutdown second first"; strings.Join(log, " ") != want {
		t.Fatalf("teardown %v, want %s", log, want)
	}
}

// A boot step that waits on the user is given up on by a quit, a lost shell or a signal.
func TestAwaitGivesUp(t *testing.T) {
	for _, tc := range []struct {
		name   string
		end    func(*shellEnd, chan os.Signal)
		exited bool
	}{
		{"quit", func(sh *shellEnd, _ chan os.Signal) { sh.send(sidecar.LaneControl, 0, `{"t":"quit"}`) }, true},
		{"shell gone", func(sh *shellEnd, _ chan os.Signal) { _ = sh.w.Close() }, false},
		{"signal", func(_ *shellEnd, signals chan os.Signal) { signals <- os.Interrupt }, false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			inR, inW := io.Pipe()
			outR, outW := io.Pipe()
			srv := sidecar.NewServer(sidecar.Options{In: inR, Out: outW, Schema: "s", Version: "v"})
			srv.Start()
			sh := &shellEnd{t: t, w: inW, r: bufio.NewReader(outR), partial: map[[2]uint64][]byte{}}
			held := make(chan struct{})
			t.Cleanup(func() {
				close(held)
				_ = inW.Close()
				_ = outR.Close()
			})
			sh.send(sidecar.LaneControl, 0, `{"t":"hello","protocol":1,"schema":"s","app":"v"}`)
			sh.next()

			signals := make(chan os.Signal, 1)
			var exited atomic.Bool
			result := make(chan bool, 1)
			go func() {
				ok, _ := srv.Await(func() { <-held }, signals, func() error { exited.Store(true); return nil })
				result <- ok
			}()
			tc.end(sh, signals)
			select {
			case ok := <-result:
				if ok || exited.Load() != tc.exited {
					t.Fatalf("ok %v exited %v, want false %v", ok, exited.Load(), tc.exited)
				}
			case <-time.After(5 * time.Second):
				t.Fatal("still waiting on the step")
			}
		})
	}
}

// OS events sent before boot is done wait for Serve and arrive in order; an unknown one is dropped.
func TestOsEventsWaitForServe(t *testing.T) {
	inR, inW := io.Pipe()
	outR, outW := io.Pipe()
	srv := sidecar.NewServer(sidecar.Options{In: inR, Out: outW, Schema: "s", Version: "v"})
	srv.Start()
	sh := &shellEnd{t: t, w: inW, r: bufio.NewReader(outR), partial: map[[2]uint64][]byte{}}
	t.Cleanup(func() {
		_ = inW.Close()
		_ = outR.Close()
		srv.Close()
	})
	sh.send(sidecar.LaneControl, 0, `{"t":"hello","protocol":1,"schema":"s","app":"v"}`)
	sh.next()
	sh.send(sidecar.LaneControl, 0, `{"t":"os","event":"filesOpened","paths":["/work/a.go"]}`)
	sh.send(sidecar.LaneControl, 0, `{"t":"os","event":"sleep"}`)
	sh.send(sidecar.LaneControl, 0, `{"t":"os","event":"wake"}`)

	events := make(chan hostcall.OsEvent, 4)
	srv.Serve(sidecar.Handlers{Os: func(e hostcall.OsEvent) { events <- e }})
	for _, want := range []hostcall.OsEvent{
		{Event: hostcall.OsFilesOpened, Paths: []string{"/work/a.go"}},
		{Event: hostcall.OsWake},
	} {
		select {
		case got := <-events:
			if !reflect.DeepEqual(got, want) {
				t.Fatalf("event %+v, want %+v", got, want)
			}
		case <-time.After(5 * time.Second):
			t.Fatalf("no event, want %+v", want)
		}
	}
}
