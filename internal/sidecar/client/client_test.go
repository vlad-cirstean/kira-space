package client_test

import (
	"bytes"
	"context"
	"encoding/json"
	"errors"
	"io"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/sidecar"
	"github.com/kirathecat/kira-studio/internal/sidecar/client"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

type svc struct {
	server  *sidecar.Server
	started chan struct{}
}

func (s *svc) Echo(text string) string { return text }

func (s *svc) Wait(ctx context.Context) (string, error) {
	s.started <- struct{}{}
	<-ctx.Done()
	return "", ctx.Err()
}

// Late answers although the caller cancelled.
func (s *svc) Late(ctx context.Context) string {
	s.started <- struct{}{}
	<-ctx.Done()
	return "late"
}

func (s *svc) Emit(n int) {
	for i := range n {
		s.server.Events().Emit("tick", i)
	}
}

func (s *svc) Ask(ctx context.Context, text string) (string, error) {
	var out hostcall.PathResult
	err := s.server.Call(ctx, hostcall.BrowserOpenURL, hostcall.URLArgs{URL: text}, &out)
	return out.Path, err
}

type pipes struct {
	conn   *client.Conn
	server *sidecar.Server
	svc    *svc
	// cut ends the backend's output, as its exit does.
	cut func()
}

func dial(t *testing.T, o client.Options, streams map[string]func(sidecar.Stream)) pipes {
	t.Helper()
	toServer, clientOut := io.Pipe()
	toClient, serverOut := io.Pipe()
	server := sidecar.NewServer(sidecar.Options{In: toServer, Out: serverOut, Schema: "hash", Version: "1.2.3"})
	s := &svc{server: server, started: make(chan struct{}, 16)}
	bindings := sidecar.NewBindings([]any{s})
	server.Start()
	server.Serve(sidecar.Handlers{Bindings: bindings, Streams: streams, Window: func(state hostcall.WindowState, answer func(any)) {
		if answer != nil && state.Event == hostcall.WindowClosing {
			answer(hostcall.CloseAnswer{Action: hostcall.CloseHide})
		}
	}})
	o.Schema = "hash"
	conn, err := client.Dial(toClient, clientOut, o)
	if err != nil {
		t.Fatal(err)
	}
	cut := func() { _ = serverOut.Close() }
	t.Cleanup(func() {
		_ = conn.Close()
		server.Close()
		cut()
	})
	return pipes{conn: conn, server: server, svc: s, cut: cut}
}

func within(t *testing.T, what string, done <-chan struct{}) {
	t.Helper()
	select {
	case <-done:
	case <-time.After(20 * time.Second):
		t.Fatalf("%s did not happen", what)
	}
}

func TestChunksInterleaved(t *testing.T) {
	const size = 9*sidecar.MaxChunk + 17
	p := dial(t, client.Options{}, map[string]func(sidecar.Stream){
		"engine": func(st sidecar.Stream) {
			for {
				b, err := st.Receive()
				if err != nil || st.Send(b) != nil {
					return
				}
			}
		},
	})
	st, err := p.conn.Open("engine")
	if err != nil {
		t.Fatal(err)
	}
	var group sync.WaitGroup
	for i := range 4 {
		group.Go(func() {
			want := strings.Repeat(string(rune('a'+i)), size+i)
			var got string
			if err := p.conn.Call(context.Background(), "svc.Echo", []any{want}, &got); err != nil {
				t.Error(err)
			} else if got != want {
				t.Errorf("echo %d: %d bytes, want %d", i, len(got), len(want))
			}
		})
		group.Go(func() {
			var small string
			if err := p.conn.Call(context.Background(), "svc.Echo", []any{"small"}, &small); err != nil || small != "small" {
				t.Errorf("small call: %q %v", small, err)
			}
		})
	}
	sent := [][]byte{bytes.Repeat([]byte{1}, size), {2}, bytes.Repeat([]byte{3}, size)}
	group.Go(func() {
		for _, b := range sent {
			if err := st.Send(b); err != nil {
				t.Error(err)
			}
		}
	})
	for i, want := range sent {
		got, err := st.Receive()
		if err != nil || !bytes.Equal(got, want) {
			t.Fatalf("stream message %d: %d bytes, %v", i, len(got), err)
		}
	}
	group.Wait()
	if err := st.(io.Closer).Close(); err != nil {
		t.Fatal(err)
	}
	if _, err := st.Receive(); !errors.Is(err, io.EOF) {
		t.Fatalf("after close: %v", err)
	}
}

func TestCancelRacesAnswer(t *testing.T) {
	p := dial(t, client.Options{}, nil)
	ctx, cancel := context.WithCancel(context.Background())
	go func() { <-p.svc.started; cancel() }()
	var got string
	if err := p.conn.Call(ctx, "svc.Late", nil, &got); err != nil || got != "late" {
		t.Fatalf("answer after cancel: %q %v", got, err)
	}
	ctx, cancel = context.WithCancel(context.Background())
	go func() { <-p.svc.started; cancel() }()
	var ie *ipcerr.Error
	if err := p.conn.Call(ctx, "svc.Wait", nil, nil); !errors.As(err, &ie) {
		t.Fatalf("cancelled call: %v", err)
	}
	for i := range 200 {
		ctx, cancel := context.WithCancel(context.Background())
		go cancel()
		if err := p.conn.Call(ctx, "svc.Echo", []any{"x"}, &got); err != nil && !errors.As(err, &ie) {
			t.Fatalf("round %d: %v", i, err)
		}
	}
	if p.conn.Err() != nil {
		t.Fatal(p.conn.Err())
	}
}

func TestEventsBeforeAnswerAndHostCalls(t *testing.T) {
	var events []string
	p := dial(t, client.Options{
		Event: func(e client.Event) { events = append(events, string(e.Payload)) },
		Host: func(_ context.Context, method string, args json.RawMessage) (any, error) {
			var a hostcall.URLArgs
			if err := json.Unmarshal(args, &a); err != nil {
				return nil, err
			}
			if a.URL == "no" {
				return nil, ipcerr.BadRequest(method + " refused")
			}
			return hostcall.PathResult{Path: a.URL + "!"}, nil
		},
	}, nil)
	if err := p.conn.Call(context.Background(), "svc.Emit", []any{100}, nil); err != nil {
		t.Fatal(err)
	}
	if len(events) != 100 || events[99] != "99" {
		t.Fatalf("events before the answer: %d", len(events))
	}
	var got string
	if err := p.conn.Call(context.Background(), "svc.Ask", []any{"yes"}, &got); err != nil || got != "yes!" {
		t.Fatalf("host call: %q %v", got, err)
	}
	var ie *ipcerr.Error
	if err := p.conn.Call(context.Background(), "svc.Ask", []any{"no"}, &got); !errors.As(err, &ie) || ie.Code != string(ipcerr.CodeBadRequest) {
		t.Fatalf("host error: %v", err)
	}
	_, answer := p.conn.Window(hostcall.WindowState{Event: hostcall.WindowClosing, Key: "w1"})
	select {
	case raw := <-answer:
		if string(raw) != `{"action":"hide"}` {
			t.Fatalf("close answer %s", raw)
		}
	case <-time.After(20 * time.Second):
		t.Fatal("no close answer")
	}
}

func TestStreamOutrunsReader(t *testing.T) {
	served := make(chan struct{})
	p := dial(t, client.Options{}, map[string]func(sidecar.Stream){
		"gitgraph": func(st sidecar.Stream) {
			defer close(served)
			chunk := make([]byte, 8<<20)
			for st.Send(chunk) == nil {
			}
		},
	})
	st, err := p.conn.Open("gitgraph")
	if err != nil {
		t.Fatal(err)
	}
	within(t, "the close of the overflowing stream", served)
	n := 0
	for {
		if _, err := st.Receive(); err != nil {
			if !errors.Is(err, io.EOF) {
				t.Fatal(err)
			}
			break
		}
		n++
	}
	if n == 0 || n > 16 {
		t.Fatalf("%d messages held", n)
	}
	var got string
	if err := p.conn.Call(context.Background(), "svc.Echo", []any{"still"}, &got); err != nil || got != "still" {
		t.Fatalf("after overflow: %q %v", got, err)
	}
}

func TestServerGoneDuringCall(t *testing.T) {
	p := dial(t, client.Options{}, nil)
	st, err := p.conn.Open("engine")
	if err != nil {
		t.Fatal(err)
	}
	go func() { <-p.svc.started; p.cut() }()
	if err := p.conn.Call(context.Background(), "svc.Wait", nil, nil); !errors.Is(err, client.ErrClosed) {
		t.Fatalf("call: %v", err)
	}
	within(t, "done", p.conn.Done())
	if p.conn.Err() != nil {
		t.Fatalf("clean end reported %v", p.conn.Err())
	}
	if _, err := st.Receive(); !errors.Is(err, io.EOF) {
		t.Fatalf("stream: %v", err)
	}
	if err := p.conn.Call(context.Background(), "svc.Echo", []any{""}, nil); !errors.Is(err, client.ErrClosed) {
		t.Fatalf("later call: %v", err)
	}
}

func TestSchemaMismatch(t *testing.T) {
	toServer, clientOut := io.Pipe()
	toClient, serverOut := io.Pipe()
	server := sidecar.NewServer(sidecar.Options{In: toServer, Out: serverOut, Schema: "a", Version: "1"})
	defer func() { server.Close(); _ = serverOut.Close() }()
	if _, err := client.Dial(toClient, clientOut, client.Options{Schema: "b"}); err == nil {
		t.Fatal("dialled a backend built from another schema")
	}
	_ = toClient.Close()
}

// A cancelled host call still hands over what the shell answers within the drain, and gives up
// after it.
func TestCancelledHostCallDrains(t *testing.T) {
	started := make(chan struct{}, 1)
	release := make(chan struct{})
	defer close(release)
	p := dial(t, client.Options{Host: func(ctx context.Context, _ string, args json.RawMessage) (any, error) {
		var a hostcall.URLArgs
		if err := json.Unmarshal(args, &a); err != nil {
			return nil, err
		}
		started <- struct{}{}
		<-ctx.Done()
		if a.URL == "hangs" {
			<-release
		}
		return hostcall.PathResult{Path: "printed before the stop"}, nil
	}}, nil)
	call := func(url string, drain time.Duration) (string, error) {
		ctx, cancel := context.WithCancel(context.Background())
		go func() { <-started; cancel() }()
		var out hostcall.PathResult
		err := p.server.CallDrain(ctx, hostcall.BrowserOpenURL, hostcall.URLArgs{URL: url}, &out, drain)
		return out.Path, err
	}

	if got, err := call("stops", 20*time.Second); err != nil || got != "printed before the stop" {
		t.Fatalf("drained answer: %q %v", got, err)
	}
	if got, err := call("hangs", 10*time.Millisecond); !errors.Is(err, context.Canceled) || got != "" {
		t.Fatalf("no answer in the drain: %q %v", got, err)
	}
}
