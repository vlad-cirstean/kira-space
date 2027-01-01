//go:build kiratest

package doorpeer_test

import (
	"context"
	"encoding/json"
	"io"
	"slices"
	"sync"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/in"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/doorwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/doorwire/doorpeer"
	"github.com/kirathecat/kira-studio/internal/boundmethods"
	"github.com/kirathecat/kira-studio/internal/sidecar"
	"github.com/kirathecat/kira-studio/internal/sidecar/client"
)

func TestCallInSendsEveryRowByName(t *testing.T) {
	var mu sync.Mutex
	var got []string
	bindings := sidecar.NewBindings(nil)
	for _, g := range in.Groups {
		bindings.Forward(doorwire.Prefix+g.Name(), func(_ context.Context, method string, _ []json.RawMessage) (any, error) {
			mu.Lock()
			defer mu.Unlock()
			got = append(got, method)
			return struct{}{}, nil
		})
	}
	serverIn, clientOut := io.Pipe()
	clientIn, serverOut := io.Pipe()
	server := sidecar.NewServer(sidecar.Options{In: serverIn, Out: serverOut, Schema: "s", Version: "v"})
	server.Start()
	server.Serve(sidecar.Handlers{Bindings: bindings})
	conn, err := client.Dial(clientIn, clientOut, client.Options{Schema: "s"})
	if err != nil {
		t.Fatal(err)
	}
	defer server.Close()
	defer func() { _ = conn.Close() }()

	peer := sidecar.NewBindings(append(doorwire.In(doorpeer.CallIn(conn)), doorwire.DoorKey{Key: doorpeer.CallKey(conn)}))
	var want []string
	for _, r := range in.Rows() {
		want = append(want, r.Name)
		if _, err := peer.Call(t.Context(), r.Name, []json.RawMessage{json.RawMessage(`{}`)}); err != nil {
			t.Errorf("%s: %v", r.Name, err)
		}
	}
	slices.Sort(got)
	slices.Sort(want)
	if !slices.Equal(got, want) {
		t.Errorf("sent %v, want %v", got, want)
	}
}

type coreSide struct {
	out.Settings
	out.Prompts
	closed []string
}

func (c *coreSide) Get(context.Context, door.Empty) (door.Settings, error) {
	return door.Settings{CacheBudgetMb: 7}, nil
}

func (c *coreSide) Close(r door.PromptRef) { c.closed = append(c.closed, r.Ref) }

func TestServeOutAppliesCallsAndNotices(t *testing.T) {
	side := &coreSide{}
	peer := doorpeer.ServeOut(doorwire.Core{Settings: side, Prompts: side})
	got, err := peer.Host(t.Context(), "DoorSettings.Get", json.RawMessage(`{}`))
	if s, ok := got.(door.Settings); err != nil || !ok || s.CacheBudgetMb != 7 {
		t.Errorf("call answered %v, %v", got, err)
	}
	if !peer.Notice("DoorPrompts.Close", json.RawMessage(`{"kind":"k","ref":"r"}`)) || !slices.Equal(side.closed, []string{"r"}) {
		t.Errorf("notice applied %v", side.closed)
	}
	if peer.Notice("kira:kept:changed", nil) {
		t.Error("a push channel read as a door notice")
	}
}

// Every out row must reach a method of the core, or the stand-in drops a door.
func TestServeOutAnswersEveryRow(t *testing.T) {
	services := []any{
		doorpeer.DoorSettings{}, doorpeer.DoorOps{}, doorpeer.DoorScripts{}, doorpeer.DoorGit{},
		doorpeer.DoorInstaller{}, doorpeer.DoorAuth{}, doorpeer.DoorDocker{}, doorpeer.DoorTasks{},
		doorpeer.DoorUserEnv{}, doorpeer.DoorApprovals{}, doorpeer.DoorPrompts{}, doorpeer.DoorDbOps{},
		doorpeer.DoorConnections{}, doorpeer.DoorProcesses{},
	}
	var got, want []string
	for _, m := range boundmethods.Of(services) {
		got = append(got, m.FullName())
	}
	for _, r := range out.Rows() {
		want = append(want, r.Name)
	}
	slices.Sort(got)
	slices.Sort(want)
	if !slices.Equal(got, want) {
		t.Errorf("answers %v, want %v", got, want)
	}
}
