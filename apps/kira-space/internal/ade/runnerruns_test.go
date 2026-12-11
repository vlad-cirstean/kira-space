package ade

import (
	"context"
	"errors"
	"sync"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/harness"
)

// heldHost is a RunnerHost that holds the named runs and fails the way a host that is offline does.
type heldHost struct {
	held    []string
	err     error
	mu      sync.Mutex
	dropped []string
}

func (h *heldHost) MCPPorts(context.Context, string) (int, int, bool) { return 0, 0, false }
func (h *heldHost) NewRun(string, func(context.Context) bool) harness.Reattachable {
	return nil
}
func (h *heldHost) NewRunGap(string, func(context.Context) bool, func()) harness.Reattachable {
	return nil
}
func (h *heldHost) LocalUp(context.Context) bool               { return h.err == nil }
func (h *heldHost) HeldRuns(context.Context) ([]string, error) { return h.held, h.err }
func (h *heldHost) DropRun(_ context.Context, id string) {
	h.mu.Lock()
	h.dropped = append(h.dropped, id)
	h.mu.Unlock()
}

// One host that cannot be asked does not stop adoption of the runs the others reported, and a
// held session with no run row (a host setup session) is dropped instead of kept for good.
func TestReattachRunsPartialAndRowless(t *testing.T) {
	db, err := storage.OpenAt(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = db.Close() })
	r, err := repos.New(db.DB)
	if err != nil {
		t.Fatal(err)
	}
	host := &heldHost{held: []string{"setup-branch1"}, err: errors.New("host h2 is offline")}
	b := &TaskBoard{deps: TaskBoardDeps{Tasks: r.AdeTasks, AgentRunner: host}}
	b.ReattachRuns(context.Background())
	if len(host.dropped) != 1 || host.dropped[0] != "setup-branch1" {
		t.Fatalf("dropped = %v, want the rowless held session despite the host error", host.dropped)
	}
}

// An adopted run whose session has no stored grants settles without a release function to call.
func TestAdoptedReleaseNilKeepsNoop(t *testing.T) {
	var a adoptedRuns
	a.add(&adoptedRun{run: model.AdeRun{ID: "r1"}, session: model.AdeSession{ID: "s1"}, release: func() {}})
	a.setRelease("s1", nil)
	for _, ad := range a.take() {
		ad.release() // a nil release would panic here
	}
}
