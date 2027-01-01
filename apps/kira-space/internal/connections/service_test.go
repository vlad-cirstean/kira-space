package connections_test

import (
	"context"
	"encoding/json"
	"path/filepath"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/google/go-cmp/cmp"
	"github.com/google/uuid"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/preconnect"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func strPtr(s string) *string { return &s }
func intPtr(i int) *int       { return &i }

type fakeBackend struct {
	mu          sync.Mutex
	lastConfig  model.ResolvedConnectionConfig
	connectN    atomic.Int64
	testN       atomic.Int64
	disconnectN atomic.Int64
	// disconnectEntered counts Disconnect calls that reached the backend, before the gate.
	disconnectEntered atomic.Int64
	release           chan struct{}
	unwind            chan struct{}
	// disconnectGate, when non-nil, blocks Disconnect until closed, like a slow real teardown.
	disconnectGate chan struct{}
	throttleCalls  []throttleCall
	connectCtxVal  any
}

type ctxKey struct{}

type throttleCall struct {
	connectionID string
	perSec       float64
}

func newFakeBackend() *fakeBackend {
	return &fakeBackend{release: make(chan struct{}), unwind: make(chan struct{})}
}

func (b *fakeBackend) Connect(ctx context.Context, cfg model.ResolvedConnectionConfig) (connections.ConnectResult, error) {
	b.mu.Lock()
	b.lastConfig = cfg
	b.connectCtxVal = ctx.Value(ctxKey{})
	b.mu.Unlock()
	n := b.connectN.Add(1)
	switch cfg.Name {
	case "slow-conn":
		select {
		case <-b.release:
		case <-ctx.Done():
			return connections.ConnectResult{}, ctx.Err()
		}
	case "blind-conn":
		<-b.release // ignores ctx
	case "stubborn-conn":
		// The first attempt honours ctx only after unwind closes, like a driver slow to notice a
		// cancel.
		if n == 1 {
			<-ctx.Done()
			<-b.unwind
			return connections.ConnectResult{}, ctx.Err()
		}
	}
	return connections.ConnectResult{ServerVersion: "1.0", Caps: map[string]any{}}, nil
}

func (b *fakeBackend) Test(ctx context.Context, cfg model.ResolvedConnectionConfig) (string, error) {
	b.mu.Lock()
	b.lastConfig = cfg
	b.mu.Unlock()
	b.testN.Add(1)
	return "1.0", nil
}

func (b *fakeBackend) Disconnect(ctx context.Context, connectionID string) error {
	b.disconnectEntered.Add(1)
	if b.disconnectGate != nil {
		<-b.disconnectGate
	}
	b.disconnectN.Add(1)
	return nil
}

func (b *fakeBackend) RunPreconnect(ctx context.Context, _ *string, _ string, _ time.Duration, run func(context.Context) error) error {
	return run(ctx)
}

func (b *fakeBackend) SetThrottle(connectionID string, perSec float64) {
	b.mu.Lock()
	defer b.mu.Unlock()
	b.throttleCalls = append(b.throttleCalls, throttleCall{connectionID: connectionID, perSec: perSec})
}

func (b *fakeBackend) throttleCallsSnapshot() []throttleCall {
	b.mu.Lock()
	defer b.mu.Unlock()
	return append([]throttleCall(nil), b.throttleCalls...)
}

func (b *fakeBackend) releaseSlow() { close(b.release) }

func (b *fakeBackend) connectCount() int { return int(b.connectN.Load()) }

func (b *fakeBackend) disconnectCount() int { return int(b.disconnectN.Load()) }

// connectEntered waits until n Backend.Connect calls are in progress (each parks in its select
// right after the count).
func (b *fakeBackend) connectEntered(t *testing.T, n int) {
	t.Helper()
	testx.WaitUntil(t, 10*time.Second, func() bool { return b.connectCount() >= n })
}

// disconnectBlocked waits until n Backend.Disconnect calls reached the gate.
func (b *fakeBackend) disconnectBlocked(t *testing.T, n int) {
	t.Helper()
	testx.WaitUntil(t, 10*time.Second, func() bool { return b.disconnectEntered.Load() >= int64(n) })
}

// connectWaiters waits until n Connect callers wait on another attempt or a teardown.
func connectWaiters(t *testing.T, n int) {
	t.Helper()
	testx.WaitBlocked(t, 10*time.Second, "chan receive", "(*Service).ConnectContext", n)
}

func (b *fakeBackend) lastConnectConfig() model.ResolvedConnectionConfig {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.lastConfig
}

type fakeAuthorizer struct {
	mu            sync.Mutex
	outcome       door.AuthOutcome
	err           error
	calls         int
	lastConfirmed bool
}

func newFakeAuthorizer() *fakeAuthorizer { return &fakeAuthorizer{outcome: door.AuthGranted} }

func (f *fakeAuthorizer) Authorize(_ context.Context, a door.AuthorizeArgs) (door.Authorization, error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.calls++
	f.lastConfirmed = a.Confirmed
	return door.Authorization{Outcome: f.outcome}, f.err
}

// harness wires migrated SQLite, a connections folder with secret store, fake backend and
// authorizer, and a real preconnect supervisor.
type harness struct {
	svc     *connections.Service
	repos   *repos.Repos
	files   *connfiles.Loader
	backend *fakeBackend
	auth    *fakeAuthorizer
}

func newHarness(t *testing.T) *harness {
	t.Helper()
	t.Setenv("KIRA_SPACE_HOME", t.TempDir())
	t.Setenv("KIRA_INSECURE_SECRETS", "1")

	db, err := storage.Open()
	if err != nil {
		t.Fatalf("storage.Open: %v", err)
	}
	t.Cleanup(func() { _ = db.Close() })

	r, err := repos.New(db.DB)
	if err != nil {
		t.Fatalf("repos.New: %v", err)
	}
	t.Cleanup(func() { _ = r.Close() })

	cipher := secrets.New()
	if !cipher.Status().Available {
		t.Fatalf("cipher unavailable: %+v", cipher.Status())
	}
	pre := preconnect.New(nil)
	backend := newFakeBackend()
	auth := newFakeAuthorizer()

	var svc *connections.Service
	files, err := connfiles.New(connfiles.Options{
		DB: db.DB, Dir: filepath.Join(t.TempDir(), "connections"),
		Secrets:  &connfiles.Secrets{Store: secrets.NewStore(db.DB, cipher), DB: db.DB},
		NewID:    uuid.NewString,
		OnChange: func(ch connfiles.Changes) { svc.ConfigChanged(ch) },
		OnForget: func(id string) { svc.Removed(id) },
	})
	if err != nil {
		t.Fatalf("connfiles.New: %v", err)
	}
	t.Cleanup(files.Close)

	svc = connections.New(connections.Deps{
		Conns: r.Connections, Files: files, Metadata: r.Metadata, Auth: auth, Backend: backend, Preconnect: pre,
	})
	svc.Start()
	t.Cleanup(svc.Shutdown)

	return &harness{svc: svc, repos: r, files: files, backend: backend, auth: auth}
}

func (h *harness) edit(t *testing.T, id string, sets ...configfs.NodeSet) {
	t.Helper()
	if err := h.files.Patch(id, sets...); err != nil {
		t.Fatalf("edit file: %v", err)
	}
}

func set(key string, value any) configfs.NodeSet {
	return configfs.NodeSet{Path: strings.Split(key, "."), Value: value}
}

// reconnected waits out the async reconnect a file change starts: one more disconnect and connect.
func (h *harness) reconnected(t *testing.T, id string, connects, disconnects int) {
	t.Helper()
	testx.WaitUntil(t, 5*time.Second, func() bool {
		return h.backend.connectCount() == connects+1 && h.backend.disconnectCount() == disconnects+1 &&
			h.svc.StateOf(id).Status == "connected"
	})
}

func fieldsInput(name string) connections.Input {
	return connections.Input{
		ConnectionFields: model.ConnectionFields{
			Name: name, Kind: "kafka", Color: "blue", Mode: "fields",
			Host: strPtr("localhost"), Port: intPtr(5432), Options: map[string]any{},
			McpReadMode: "allow", McpWriteMode: "prompt", McpDdlMode: "deny",
		},
	}
}

func mustCreate(t *testing.T, svc *connections.Service, in connections.Input) model.ConnectionSummary {
	t.Helper()
	created, err := svc.Create(in)
	if err != nil {
		t.Fatalf("Create: %v", err)
	}
	return created
}

func TestInFlightConnectDedupe(t *testing.T) {
	h := newHarness(t)
	created := mustCreate(t, h.svc, fieldsInput("slow-conn"))

	const n = 8
	results := make([]model.ConnectionState, n)
	errs := make([]error, n)
	var wg sync.WaitGroup
	wg.Add(n)
	for i := 0; i < n; i++ {
		go func(i int) {
			defer wg.Done()
			results[i], errs[i] = h.svc.Connect(created.ID)
		}(i)
	}

	h.backend.connectEntered(t, 1)
	connectWaiters(t, n-1)
	h.backend.releaseSlow()
	wg.Wait()

	for i, err := range errs {
		if err != nil {
			t.Fatalf("Connect[%d]: %v", i, err)
		}
		if results[i].Status != "connected" {
			t.Fatalf("Connect[%d].Status = %q, want connected", i, results[i].Status)
		}
		if diff := cmp.Diff(results[0], results[i]); diff != "" {
			t.Errorf("Connect[%d] mismatch vs Connect[0] (-want +got):\n%s", i, diff)
		}
	}

	if n := h.backend.connectCount(); n != 1 {
		t.Errorf("Backend.Connect was called %d times, want exactly 1", n)
	}
}

func TestDisconnectWhileConnectingAbortsTheInFlightAttempt(t *testing.T) {
	h := newHarness(t)
	created := mustCreate(t, h.svc, fieldsInput("slow-conn"))

	type connectResult struct {
		state model.ConnectionState
		err   error
	}
	connectDone := make(chan connectResult, 1)
	go func() {
		state, err := h.svc.Connect(created.ID)
		connectDone <- connectResult{state, err}
	}()

	h.backend.connectEntered(t, 1)

	disconnectState, err := h.svc.Disconnect(created.ID)
	if err != nil {
		t.Fatalf("Disconnect: %v", err)
	}
	if disconnectState.Status != "disconnected" {
		t.Fatalf("Disconnect status = %q, want disconnected", disconnectState.Status)
	}

	h.backend.releaseSlow()
	result := <-connectDone
	if result.err != nil {
		t.Fatalf("Connect: %v", result.err)
	}
	if result.state.Status == "connected" {
		t.Fatalf("Connect's own result = %q after a racing Disconnect, want anything but connected", result.state.Status)
	}

	// The critical assertion: StateOf must not flip back to "connected" after the cancelled attempt
	// finishes.
	if got := h.svc.StateOf(created.ID).Status; got == "connected" {
		t.Fatalf("StateOf after the aborted attempt finished = %q, want it to stay disconnected", got)
	}
}

func TestRemoveWhileConnectingAbortsTheInFlightAttemptAndLeavesNoStateEntry(t *testing.T) {
	h := newHarness(t)
	created := mustCreate(t, h.svc, fieldsInput("slow-conn"))

	connectDone := make(chan struct{})
	go func() {
		_, _ = h.svc.Connect(created.ID)
		close(connectDone)
	}()

	h.backend.connectEntered(t, 1)

	if err := h.svc.Remove(created.ID); err != nil {
		t.Fatalf("Remove: %v", err)
	}

	h.backend.releaseSlow()
	<-connectDone

	for _, st := range h.svc.States() {
		if st.ConnectionID == created.ID {
			t.Fatalf("States() still carries an entry for the removed id: %+v", st)
		}
	}
}

func TestConnectContextCarriesValuesButNotCancellation(t *testing.T) {
	h := newHarness(t)
	created := mustCreate(t, h.svc, fieldsInput("ctx-conn"))

	ctx, cancel := context.WithCancel(context.WithValue(context.Background(), ctxKey{}, "mcp"))
	cancel()
	state, err := h.svc.ConnectContext(ctx, created.ID)
	if err != nil {
		t.Fatalf("ConnectContext: %v", err)
	}
	if state.Status != "connected" {
		t.Fatalf("status = %q, want connected despite a cancelled caller ctx", state.Status)
	}
	h.backend.mu.Lock()
	defer h.backend.mu.Unlock()
	if h.backend.connectCtxVal != "mcp" {
		t.Fatalf("backend ctx value = %v, want mcp", h.backend.connectCtxVal)
	}
}

func TestConnectAfterDisconnectStartsFreshAttempt(t *testing.T) {
	h := newHarness(t)
	created := mustCreate(t, h.svc, fieldsInput("stubborn-conn"))

	firstDone := make(chan struct{})
	go func() {
		_, _ = h.svc.Connect(created.ID)
		close(firstDone)
	}()
	h.backend.connectEntered(t, 1)

	disconnectDone := make(chan struct{})
	go func() {
		_, _ = h.svc.Disconnect(created.ID)
		close(disconnectDone)
	}()
	testx.WaitBlocked(t, 10*time.Second, "chan receive", "(*Service).abortInFlight", 1)

	secondDone := make(chan model.ConnectionState, 1)
	go func() {
		state, _ := h.svc.Connect(created.ID)
		secondDone <- state
	}()
	connectWaiters(t, 2) // the unwinding first attempt also parks in ConnectContext

	select {
	case <-disconnectDone:
		t.Fatal("Disconnect returned while the cancelled attempt was still unwinding")
	default:
	}

	close(h.backend.unwind)
	<-firstDone
	<-disconnectDone
	if state := <-secondDone; state.Status != "connected" {
		t.Fatalf("second Connect status = %q, want connected (a fresh attempt)", state.Status)
	}
	if got := h.backend.connectCount(); got != 2 {
		t.Fatalf("Backend.Connect calls = %d, want 2", got)
	}
}

func TestConnectWaiterDoesNotRestartDuringTeardown(t *testing.T) {
	teardowns := map[string]func(svc *connections.Service, id string){
		"Disconnect": func(svc *connections.Service, id string) { _, _ = svc.Disconnect(id) },
		"Remove":     func(svc *connections.Service, id string) { _ = svc.Remove(id) },
	}
	for name, teardown := range teardowns {
		t.Run(name, func(t *testing.T) {
			h := newHarness(t)
			created := mustCreate(t, h.svc, fieldsInput("slow-conn"))
			h.backend.disconnectGate = make(chan struct{})

			var wg sync.WaitGroup
			for i := range 2 { // A runs the attempt, B waits on it
				wg.Add(1)
				go func() {
					defer wg.Done()
					_, _ = h.svc.Connect(created.ID)
				}()
				if i == 0 {
					h.backend.connectEntered(t, 1)
				} else {
					connectWaiters(t, 1)
				}
			}

			teardownDone := make(chan struct{})
			go func() {
				teardown(h.svc, created.ID)
				close(teardownDone)
			}()
			h.backend.disconnectBlocked(t, 1)
			// Absence window: a restarting waiter would connect right after the abort.
			time.Sleep(200 * time.Millisecond)

			if got := h.backend.connectCount(); got != 1 {
				t.Errorf("Backend.Connect calls during teardown = %d, want 1 (no waiter restart)", got)
			}
			close(h.backend.disconnectGate)
			h.backend.releaseSlow() // keeps a regressed restart from hanging wg.Wait
			<-teardownDone
			wg.Wait()

			if got := h.backend.connectCount(); got != 1 {
				t.Errorf("Backend.Connect calls = %d, want 1", got)
			}
			if got := h.svc.StateOf(created.ID).Status; got == "connected" {
				t.Errorf("status after teardown = %q, want not connected", got)
			}
		})
	}
}

// A connect that resolved its config before a file edit must not finish on the old
// ReadOnly/destination.
func TestUpdateWhileConnectingReconnectsOnTheNewConfig(t *testing.T) {
	h := newHarness(t)
	created := mustCreate(t, h.svc, fieldsInput("slow-conn"))

	connectDone := make(chan struct{})
	go func() {
		_, _ = h.svc.Connect(created.ID)
		close(connectDone)
	}()
	h.backend.connectEntered(t, 1)

	h.edit(t, created.ID, set("read_only", true))
	h.backend.releaseSlow()

	<-connectDone
	testx.WaitUntil(t, 5*time.Second, func() bool {
		return h.backend.connectCount() == 2 && h.svc.StateOf(created.ID).Status == "connected"
	})
	if !h.backend.lastConnectConfig().ReadOnly {
		t.Error("reconnect did not carry ReadOnly=true")
	}
}

func TestConnectRefusesAfterShutdown(t *testing.T) {
	h := newHarness(t)
	created := mustCreate(t, h.svc, fieldsInput("conn"))

	h.svc.Shutdown()

	if _, err := h.svc.Connect(created.ID); err == nil {
		t.Fatal("Connect succeeded after Shutdown, want a refusal")
	}
}

func TestShutdownWaitsOutInFlightConnectBeforeStoppingPreconnect(t *testing.T) {
	h := newHarness(t)
	created := mustCreate(t, h.svc, fieldsInput("blind-conn"))

	connectDone := make(chan struct{})
	go func() {
		_, _ = h.svc.Connect(created.ID)
		close(connectDone)
	}()

	h.backend.connectEntered(t, 1)

	shutdownDone := make(chan struct{})
	go func() {
		h.svc.Shutdown()
		close(shutdownDone)
	}()

	select {
	case <-shutdownDone:
		t.Fatal("Shutdown returned while the in-flight Connect was still blocked on Backend.Connect — it must wait for the attempt to unwind before calling Preconnect.StopAll")
	case <-time.After(200 * time.Millisecond):
	}

	h.backend.releaseSlow()
	<-connectDone
	<-shutdownDone

	if got := h.svc.StateOf(created.ID).Status; got == "connected" {
		t.Fatalf("StateOf after Shutdown = %q, want the cancelled attempt to never finalize as connected", got)
	}
	if _, err := h.svc.Connect(created.ID); err == nil {
		t.Fatal("Connect succeeded after Shutdown, want a refusal")
	}
}

func TestUpdateAppliesThrottleLiveOnlyWhenConnected(t *testing.T) {
	h := newHarness(t)

	t.Run("connected: a file edit pushes the new rate live", func(t *testing.T) {
		created := mustCreate(t, h.svc, fieldsInput("throttle-connected"))
		if _, err := h.svc.Connect(created.ID); err != nil {
			t.Fatalf("Connect: %v", err)
		}
		// attemptConnect calls SetThrottle(id, 0) on the way to Connect; only the last call
		// matters.

		h.edit(t, created.ID, set("throttle_per_sec", 7.5))

		testx.WaitUntil(t, 5*time.Second, func() bool {
			calls := h.backend.throttleCallsSnapshot()
			if len(calls) == 0 {
				return false
			}
			last := calls[len(calls)-1]
			return last.connectionID == created.ID && last.perSec == 7.5
		})
	})

	t.Run("disconnected: a file edit installs nothing", func(t *testing.T) {
		created := mustCreate(t, h.svc, fieldsInput("throttle-disconnected"))

		h.edit(t, created.ID, set("throttle_per_sec", 3))

		for _, c := range h.backend.throttleCallsSnapshot() {
			if c.connectionID == created.ID {
				t.Errorf("unexpected SetThrottle(%s, %v) for a never-connected connection", c.connectionID, c.perSec)
			}
		}
	})
}

// A connected adapter and both caches are stamped with the Connect-time config and never revisit
// it, so a file edit must reconnect.
func TestFileEditReconnectsALiveConnectionOnDestinationOrReadOnlyChange(t *testing.T) {
	connected := func(t *testing.T, name string) (*harness, model.ConnectionSummary, int, int) {
		t.Helper()
		h := newHarness(t)
		created := mustCreate(t, h.svc, fieldsInput(name))
		if _, err := h.svc.Connect(created.ID); err != nil {
			t.Fatalf("Connect: %v", err)
		}
		return h, created, h.backend.connectCount(), h.backend.disconnectCount()
	}

	t.Run("toggling read_only on a live connection reconnects", func(t *testing.T) {
		h, created, connects, disconnects := connected(t, "ro-toggle")
		h.edit(t, created.ID, set("read_only", true))
		h.reconnected(t, created.ID, connects, disconnects)
		if !h.backend.lastConnectConfig().ReadOnly {
			t.Error("reconnect did not carry the new ReadOnly=true through to Backend.Connect")
		}
	})

	t.Run("changing the destination (host) on a live connection reconnects", func(t *testing.T) {
		h, created, connects, disconnects := connected(t, "dest-change")
		h.edit(t, created.ID, set("host", "prod.example.internal"))
		h.reconnected(t, created.ID, connects, disconnects)
		gotHost := h.backend.lastConnectConfig().Host
		if gotHost == nil || *gotHost != "prod.example.internal" {
			t.Errorf("reconnect config Host = %v, want prod.example.internal", gotHost)
		}
	})

	t.Run("a cosmetic-only edit (color) on a live connection does not reconnect", func(t *testing.T) {
		h, created, connects, disconnects := connected(t, "cosmetic-only")
		h.edit(t, created.ID, set("color", "red"))
		time.Sleep(300 * time.Millisecond) // a regressed reconnect starts on its own goroutine
		if got := h.backend.connectCount(); got != connects {
			t.Errorf("Backend.Connect calls = %d, want %d (no reconnect for a cosmetic-only edit)", got, connects)
		}
		if got := h.backend.disconnectCount(); got != disconnects {
			t.Errorf("Backend.Disconnect calls = %d, want %d (no reconnect for a cosmetic-only edit)", got, disconnects)
		}
	})

	t.Run("changing read_only on a disconnected connection does not attempt a reconnect", func(t *testing.T) {
		h := newHarness(t)
		created := mustCreate(t, h.svc, fieldsInput("ro-disconnected"))
		connects := h.backend.connectCount()
		h.edit(t, created.ID, set("read_only", true))
		time.Sleep(300 * time.Millisecond)
		if got := h.backend.connectCount(); got != connects {
			t.Errorf("Backend.Connect calls = %d, want %d (nothing live to reconnect)", got, connects)
		}
	})
}

func TestConnectKeepsMetadataCacheAndEmitsInvalidation(t *testing.T) {
	h := newHarness(t)
	created := mustCreate(t, h.svc, fieldsInput("keeps-metadata"))

	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})
	if err := h.repos.Metadata.Put(created.ID, path, "children", json.RawMessage(`["x"]`)); err != nil {
		t.Fatalf("seed metadata_cache row: %v", err)
	}

	var invalidated []string
	unsubscribe := h.svc.OnMetadataInvalidated(func(connectionID string) {
		invalidated = append(invalidated, connectionID)
	})
	defer unsubscribe()

	if _, err := h.svc.Connect(created.ID); err != nil {
		t.Fatalf("Connect: %v", err)
	}

	got, _, err := h.repos.Metadata.Get(created.ID, path, "children")
	if err != nil {
		t.Fatalf("Get: %v", err)
	}
	if got == nil {
		t.Error("metadata_cache row was deleted by Connect — want it kept (P24 D6)")
	}

	if len(invalidated) != 1 || invalidated[0] != created.ID {
		t.Errorf("metadataInvalidated emissions = %v, want exactly [%s]", invalidated, created.ID)
	}
}

func TestMarkLostOwnsTeardownSlot(t *testing.T) {
	setup := func(t *testing.T) (*harness, string) {
		h := newHarness(t)
		created := mustCreate(t, h.svc, fieldsInput("lost-conn"))
		if _, err := h.svc.Connect(created.ID); err != nil {
			t.Fatalf("Connect: %v", err)
		}
		h.backend.disconnectGate = make(chan struct{})
		return h, created.ID
	}
	lost := func(h *harness, id string) chan struct{} {
		done := make(chan struct{})
		go func() { h.svc.MarkLost(id, "probe failed"); close(done) }()
		h.backend.disconnectBlocked(t, 1) // MarkLost is now blocked in Backend.Disconnect
		return done
	}

	t.Run("a Connect waits the teardown out", func(t *testing.T) {
		h, id := setup(t)
		lostDone := lost(h, id)
		connectDone := make(chan struct{})
		go func() { _, _ = h.svc.Connect(id); close(connectDone) }()
		connectWaiters(t, 1)
		if n := h.backend.connectCount(); n != 1 {
			t.Fatalf("connect count = %d during teardown, want 1", n)
		}
		close(h.backend.disconnectGate)
		<-lostDone
		<-connectDone
		if st := h.svc.StateOf(id).Status; st != "connected" {
			t.Fatalf("state = %q, want connected by the fresh attempt", st)
		}
	})

	t.Run("a joining Disconnect owns the final state", func(t *testing.T) {
		h, id := setup(t)
		lostDone := lost(h, id)
		discDone := make(chan struct{})
		go func() { _, _ = h.svc.Disconnect(id); close(discDone) }()
		h.backend.disconnectBlocked(t, 2) // past beginTeardown, so MarkLost sees the join
		close(h.backend.disconnectGate)
		<-lostDone
		<-discDone
		if st := h.svc.StateOf(id).Status; st != "disconnected" {
			t.Fatalf("state = %q, want disconnected", st)
		}
	})
}
