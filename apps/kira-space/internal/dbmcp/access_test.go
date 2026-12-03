package dbmcp

import (
	"context"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// fakeConnsReader is a ConnectionsReader stub that drives connectForQuery and records whether Connect was called.
type fakeConnsReader struct {
	state        model.ConnectionState
	connectState model.ConnectionState
	connectErr   error
	connectCalls int
}

func (f *fakeConnsReader) List() ([]model.ConnectionSummary, error) { return nil, nil }

func (f *fakeConnsReader) StateOf(string) model.ConnectionState { return f.state }

func (f *fakeConnsReader) ConnectContext(context.Context, string) (model.ConnectionState, error) {
	f.connectCalls++
	return f.connectState, f.connectErr
}

func TestConnectForQuerySkipsReconnectWhenAlreadyConnected(t *testing.T) {
	conns := &fakeConnsReader{state: model.ConnectionState{ConnectionID: "c1", Status: "connected"}}
	s := &Server{cfg: Config{Conns: conns}}

	state, err := s.connectForQuery(context.Background(), "c1")
	if err != nil {
		t.Fatalf("connectForQuery returned err = %v, want nil", err)
	}
	if state.Status != "connected" {
		t.Fatalf("state.Status = %q, want connected", state.Status)
	}
	if conns.connectCalls != 0 {
		t.Fatalf("Connect called %d times, want 0 for an already-connected connection", conns.connectCalls)
	}
}

// TestConnectForQueryConnectsWhenNotConnected: a not-yet-connected connection dials Connect exactly once, on demand.
func TestConnectForQueryConnectsWhenNotConnected(t *testing.T) {
	want := model.ConnectionState{ConnectionID: "c1", Status: "connected"}
	conns := &fakeConnsReader{
		state:        model.ConnectionState{ConnectionID: "c1", Status: "disconnected"},
		connectState: want,
	}
	s := &Server{cfg: Config{Conns: conns}}

	state, err := s.connectForQuery(context.Background(), "c1")
	if err != nil {
		t.Fatalf("connectForQuery returned err = %v, want nil", err)
	}
	if state.Status != "connected" {
		t.Fatalf("state.Status = %q, want connected", state.Status)
	}
	if conns.connectCalls != 1 {
		t.Fatalf("Connect called %d times, want 1 for a not-yet-connected connection", conns.connectCalls)
	}
}

func TestConnectStateErrorSurfacesConnectionsOwnError(t *testing.T) {
	msg := "connection refused"
	got := connectStateError(model.ConnectionState{Status: "error", Error: &msg})
	if got == "" {
		t.Fatal("connectStateError returned empty string")
	}
	if !strings.Contains(got, msg) {
		t.Fatalf("connectStateError = %q, want it to contain %q", got, msg)
	}
}
