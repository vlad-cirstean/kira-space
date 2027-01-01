package proofflow

import (
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/proof"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

// Contract proof-stale; tests/ui/studio/proof-stale.spec.ts is the UI half.

const (
	staleScenario = "proof-stale"
	staleWait     = 20 * time.Second
	staleQuiet    = 900 * time.Millisecond
)

var staleMask = flowtest.Mask("id", "closedAt", "createdAt", "linkedAt", "token")

// named reports an event that names the session.
func named(t *testing.T, id string) func(wireapp.Event) bool {
	return func(ev wireapp.Event) bool {
		var c proof.Changed
		ev.Decode(t, &c)
		return c.SessionID == id
	}
}

// namedSince counts the events naming the session since mark.
func namedSince(t *testing.T, f *fixture, mark int, id string) int {
	n := 0
	for _, ev := range f.app.Events.Since(mark, proof.ChannelChanged) {
		if named(t, id)(ev) {
			n++
		}
	}
	return n
}

func TestProofStaleSignal(t *testing.T) {
	f := newFixture(t)
	s := f.save(t, "Login", tableStep("rows"))
	f.app.Events.Wait(t, proof.ChannelChanged, named(t, s.ID), staleWait)
	loaded := session(t, f.app, s.ID)

	mark := f.app.Events.Mark()
	f.save(t, "Login", tableStep("rows changed"))
	ev := f.app.Events.WaitAfter(t, mark, proof.ChannelChanged, named(t, s.ID), staleWait)
	time.Sleep(staleQuiet)
	if n := namedSince(t, f, mark, s.ID); n != 1 {
		t.Fatalf("proof events = %d, want exactly one for an accepted edit", n)
	}

	changed := session(t, f.app, s.ID)
	if changed.Version == loaded.Version {
		t.Fatalf("version = %q before and after the edit", loaded.Version)
	}
	if changed.Current.Rev != loaded.Current.Rev+1 {
		t.Fatalf("rev = %d, want %d: an accepted edit bumps it", changed.Current.Rev, loaded.Current.Rev+1)
	}

	opts := []flowtest.ContractOption{staleMask, flowtest.Replace(s.ID, "session-1"),
		flowtest.Replace(loaded.Version, "<version:loaded>"), flowtest.Replace(changed.Version, "<version:changed>")}
	f.app.Contract(t, staleScenario, "ProofService.Session#loaded", loaded, opts...)
	f.app.Contract(t, staleScenario, "ProofService.Session#changed", changed, opts...)
	f.app.Contract(t, staleScenario, "event:"+ev.Channel+"#acceptedEdit", ev.Data, opts...)
}

func TestProofStaleUserPaths(t *testing.T) {
	f := newFixture(t)
	s := f.save(t, "Login", tableStep("rows"))
	f.app.Events.Wait(t, proof.ChannelChanged, named(t, s.ID), staleWait)
	f.newest(t) // a later proof: Login is older

	// A hand save on disk applies nothing: Kira offers no review, the user does not edit proofs.
	before := session(t, f.app, s.ID)
	mark := f.app.Events.Mark()
	f.write(t, "Login", []map[string]any{tableStep("rows by hand")})
	time.Sleep(staleQuiet)
	if n := namedSince(t, f, mark, s.ID); n != 0 {
		t.Fatalf("%d proof events for a hand save, want none", n)
	}
	if after := session(t, f.app, s.ID); after.Version != before.Version {
		t.Fatalf("version = %q after a hand save, want %q", after.Version, before.Version)
	}

	// Another agent's edit of an older proof lands as the next revision, one event each.
	mark = f.app.Events.Mark()
	f.edit(t, "Login", tableStep("first proposal"))
	f.app.Events.WaitAfter(t, mark, proof.ChannelChanged, named(t, s.ID), staleWait)
	first := session(t, f.app, s.ID)
	if first.Current.Steps[0].Description != "first proposal" {
		t.Fatalf("detail = %+v, want the edit current", first)
	}
	mark = f.app.Events.Mark()
	f.edit(t, "Login", tableStep("second proposal"))
	f.app.Events.WaitAfter(t, mark, proof.ChannelChanged, named(t, s.ID), staleWait)
	second := session(t, f.app, s.ID)
	if second.Current.Rev != first.Current.Rev+1 || second.Version == first.Version {
		t.Fatalf("second edit = %+v after %+v, want a new revision and version", second, first)
	}

	// An agent pass over a deleted folder removes the proof.
	del := f.idOf(t, "Newest")
	mark = f.app.Events.Mark()
	if err := os.RemoveAll(filepath.Join(f.folder, "proofs", "newest")); err != nil {
		t.Fatal(err)
	}
	f.syncFiles(t, "session-2", []string{"proofs/newest/proof.md"})
	ev := f.app.Events.WaitAfter(t, mark, proof.ChannelChanged, named(t, del), staleWait)
	time.Sleep(staleQuiet)
	if n := namedSince(t, f, mark, del); n != 1 {
		t.Fatalf("proof events = %d for the delete, want one", n)
	}
	if _, err := f.app.W.Proof.Session(bridge.ProofSessionArgs{SessionID: del}); err == nil {
		t.Fatal("Session of a deleted proof answered, want not found")
	}
	f.app.Contract(t, staleScenario, "event:"+ev.Channel+"#deleted", ev.Data, staleMask, flowtest.Replace(del, "session-1"))
}
