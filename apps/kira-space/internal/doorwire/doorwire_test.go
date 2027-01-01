package doorwire_test

import (
	"context"
	"encoding/json"
	"errors"
	"io"
	"reflect"
	"slices"
	"strconv"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/in"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/doorwire"
	"github.com/kirathecat/kira-studio/internal/boundmethods"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/sidecar"
	"github.com/kirathecat/kira-studio/internal/sidecar/client"
)

// connect joins a server, serving h, to a client with opts.
func connect(t *testing.T, h sidecar.Handlers, opts client.Options) (*sidecar.Server, *client.Conn) {
	t.Helper()
	serverIn, clientOut := io.Pipe()
	clientIn, serverOut := io.Pipe()
	server := sidecar.NewServer(sidecar.Options{In: serverIn, Out: serverOut, Schema: "s", Version: "v"})
	server.Start()
	server.Serve(h)
	opts.Schema = "s"
	conn, err := client.Dial(clientIn, clientOut, opts)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() {
		_ = conn.Close()
		server.Close()
	})
	return server, conn
}

// seen records what crosses, by name in arrival order.
type seen struct {
	mu    sync.Mutex
	names []string
}

func (s *seen) add(name string) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.names = append(s.names, name)
}

func (s *seen) wait(t *testing.T, n int) []string {
	t.Helper()
	deadline := time.Now().Add(10 * time.Second)
	for {
		s.mu.Lock()
		got := slices.Clone(s.names)
		s.mu.Unlock()
		if len(got) >= n {
			return got
		}
		if time.Now().After(deadline) {
			t.Fatalf("%d messages arrived, want %d: %v", len(got), n, got)
		}
		time.Sleep(time.Millisecond)
	}
}

func TestOutSendsEveryRowByName(t *testing.T) {
	var calls, notices seen
	server, _ := connect(t, sidecar.Handlers{}, client.Options{
		Host: func(_ context.Context, method string, _ json.RawMessage) (any, error) {
			calls.add(method)
			return struct{}{}, nil
		},
		Event: func(e client.Event) { notices.add(e.Channel) },
	})
	core := reflect.ValueOf(doorwire.Out(server, nil))
	for _, group := range out.Groups {
		field := core.FieldByName(group.Name())
		for m := range group.Methods() {
			args := []reflect.Value{reflect.Zero(m.Type.In(m.Type.NumIn() - 1))}
			if m.Type.NumIn() == 2 {
				args = append([]reflect.Value{reflect.ValueOf(t.Context())}, args...)
			}
			results := field.MethodByName(m.Name).Call(args)
			if len(results) == 2 && !results[1].IsNil() {
				t.Errorf("%s.%s: %v", group.Name(), m.Name, results[1])
			}
		}
	}
	var wantCalls, wantNotices []string
	for _, r := range out.Rows() {
		if r.Result == nil {
			wantNotices = append(wantNotices, r.Name)
		} else {
			wantCalls = append(wantCalls, r.Name)
		}
	}
	for _, c := range []struct {
		what      string
		got, want []string
	}{
		{"calls", calls.wait(t, len(wantCalls)), wantCalls},
		{"notices", notices.wait(t, len(wantNotices)), wantNotices},
	} {
		slices.Sort(c.got)
		slices.Sort(c.want)
		if !slices.Equal(c.got, c.want) {
			t.Errorf("%s sent %v, want %v", c.what, c.got, c.want)
		}
	}
}

func TestInBindsEveryRowByName(t *testing.T) {
	var got, want []string
	for _, m := range boundmethods.Of(append(doorwire.In(doorwire.Block{}), doorwire.DoorKey{})) {
		got = append(got, m.FullName())
	}
	for _, r := range in.Rows() {
		want = append(want, r.Name)
	}
	slices.Sort(got)
	slices.Sort(want)
	if !slices.Equal(got, want) {
		t.Errorf("bound %v, want %v", got, want)
	}
}

func TestNoticesKeepOrderWithPushEvents(t *testing.T) {
	var events seen
	server, _ := connect(t, sidecar.Handlers{}, client.Options{Event: func(e client.Event) {
		var p door.PromptRef
		var n int
		if e.Channel == "DoorPrompts.Close" {
			_ = json.Unmarshal(e.Payload, &p)
		} else {
			_ = json.Unmarshal(e.Payload, &n)
			p.Ref = strconv.Itoa(n)
		}
		events.add(p.Ref)
	}})
	core := doorwire.Out(server, nil)
	var want []string
	for i := range 2000 {
		if i%2 == 0 {
			core.Prompts.Close(door.PromptRef{Ref: strconv.Itoa(i)})
		} else {
			core.Events.Emit("kira:kept:changed", i)
		}
		want = append(want, strconv.Itoa(i))
	}
	if got := events.wait(t, len(want)); !slices.Equal(got, want) {
		t.Error("notices and events arrived out of order")
	}
}

func TestOversizeApprovalIsDenied(t *testing.T) {
	var events seen
	server, _ := connect(t, sidecar.Handlers{}, client.Options{Event: func(e client.Event) { events.add(e.Channel) }})
	denied := make(chan string, 1)
	core := doorwire.Out(server, func(ref, reason string) { denied <- ref + ": " + reason })
	core.Approvals.Put(door.Approval{
		ID: "db.query:r1", Kind: "db.query", Payload: json.RawMessage(`"` + strings.Repeat("a", 64<<20) + `"`),
	})
	select {
	case got := <-denied:
		if !strings.HasPrefix(got, "r1: ") || !strings.Contains(got, "too large") {
			t.Errorf("denied with %q", got)
		}
	case <-time.After(10 * time.Second):
		t.Fatal("the approval was not denied")
	}
	core.Approvals.Remove(door.ApprovalRef{ID: "db.query:r1"})
	if got := events.wait(t, 1); !slices.Equal(got, []string{"DoorApprovals.Remove"}) {
		t.Errorf("events %v", got)
	}
}

// waitOps blocks its call until the context ends.
type waitOps struct {
	in.Ops
	started, ended chan struct{}
}

func (w waitOps) Cancel(ctx context.Context, _ door.OpRef) (door.OpCancelled, error) {
	close(w.started)
	<-ctx.Done()
	close(w.ended)
	return door.OpCancelled{}, ctx.Err()
}

func await(t *testing.T, what string, ch <-chan struct{}) {
	t.Helper()
	select {
	case <-ch:
	case <-time.After(10 * time.Second):
		t.Fatal(what + " did not happen")
	}
}

func TestCancelCrossesBothWaysAndALostCoreIsUnavailable(t *testing.T) {
	block := waitOps{started: make(chan struct{}), ended: make(chan struct{})}
	coreStarted, coreEnded := make(chan struct{}), make(chan struct{})
	server, conn := connect(t,
		sidecar.Handlers{Bindings: sidecar.NewBindings(doorwire.In(doorwire.Block{Ops: block}))},
		client.Options{Host: func(ctx context.Context, _ string, _ json.RawMessage) (any, error) {
			close(coreStarted)
			<-ctx.Done()
			close(coreEnded)
			return nil, ctx.Err()
		}},
	)
	core := doorwire.Out(server, nil)

	ctx, cancel := context.WithCancel(t.Context())
	done := make(chan error, 1)
	go func() { done <- conn.Call(ctx, "DoorOps.Cancel", []any{door.OpRef{OpID: "o"}}, nil) }()
	await(t, "the block call", block.started)
	cancel()
	await(t, "the cancel reaching the block", block.ended)
	<-done

	ctx, cancel = context.WithCancel(t.Context())
	go func() {
		_, err := core.Scripts.Wait(ctx, door.ScriptRunRef{RunID: "r"})
		done <- err
	}()
	await(t, "the core call", coreStarted)
	cancel()
	await(t, "the cancel reaching the core", coreEnded)
	if err := <-done; !errors.Is(err, context.Canceled) {
		t.Errorf("cancelled call: %v", err)
	}

	_ = conn.Close()
	await(t, "the end of the connection", server.Done())
	_, err := core.Settings.Get(t.Context(), door.Empty{})
	var ie *ipcerr.Error
	if !errors.As(err, &ie) || ie.Code != string(ipcerr.CodeUnavailable) {
		t.Errorf("call without a core: %v", err)
	}
}
