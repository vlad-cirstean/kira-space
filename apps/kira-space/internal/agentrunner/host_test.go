package agentrunner

import (
	"context"
	"errors"
	"log/slog"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
)

const testLinkWait = 50 * time.Millisecond

// deadTransport never links, as a runner that is down.
type deadTransport struct{}

func (deadTransport) Dial(context.Context) (transport.Link, error) {
	return nil, errors.New("runner down")
}
func (deadTransport) Name() string { return "dead" }

func newDownHost(t *testing.T) (*Host, *repos.RunnerSessionsRepo) {
	t.Helper()
	db, err := storage.OpenAt(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = db.Close() })
	store := &repos.RunnerSessionsRepo{DB: db.DB}
	h := &Host{
		cfg:      Config{Store: store, Log: slog.Default(), Version: "v1"},
		linkWait: testLinkWait,
		olders:   map[string]*client.Client{},
		users:    map[*client.Client]int{},
	}
	h.cl = client.New(client.Config{Transport: deadTransport{}, Store: store, Log: slog.Default()})
	t.Cleanup(h.cl.Close)
	return h, store
}

// A kill that cannot reach the runner keeps the row, so a later start retries it.
func TestKillOrphanKeepsRowWhileRunnerIsDown(t *testing.T) {
	h, store := newDownHost(t)
	row := repos.RunnerSession{SessionID: "s1", HostID: h.ID(), RunnerVer: "v1", Kind: proto.ModePTY, Owner: "run1"}
	if err := store.Put(row); err != nil {
		t.Fatal(err)
	}
	if h.killOrphan(h.cl, "s1") {
		t.Fatal("killOrphan reported a kill with no link")
	}
	rows, err := store.ListByHost(h.ID())
	if err != nil || len(rows) != 1 {
		t.Fatalf("rows = %+v, %v; want the row kept", rows, err)
	}
	h.StopStrayScripts(nil) // still down: the row stays
	if rows, _ := store.ListByHost(h.ID()); len(rows) != 1 {
		t.Fatalf("rows after sweep = %+v; want the row kept", rows)
	}
}

// A caller's cancel says nothing about the runner, so it must not start the probe backoff.
func TestScriptMCPPortCancelDoesNotMarkDown(t *testing.T) {
	h, _ := newDownHost(t)
	ctx, cancel := context.WithCancel(context.Background())
	cancel()
	if _, ok := h.ScriptMCPPort(ctx); ok {
		t.Fatal("ok on a cancelled context")
	}
	if h.probeDown() {
		t.Fatal("a cancelled caller marked the runner down")
	}
}
