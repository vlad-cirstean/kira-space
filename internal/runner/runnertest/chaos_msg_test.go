package runnertest

import (
	"math/rand/v2"
	"testing"

	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/journal"
)

func injected(t *testing.T, inj *Injector) func(*client.Config) {
	return func(c *client.Config) { c.Intercept = inj.Intercept }
}

// Records delivered twice: the client applies each seq once, so the desktop view is complete,
// dense and in order.
func TestChaosDuplicate(t *testing.T) {
	Leaks(t)
	Each(t, func(t *testing.T, r *rand.Rand) {
		state := t.TempDir()
		srv := InProcess(t, state, nil)
		inj := NewInjector(r, 0, 0.4)
		c := NewClient(t, Unix(state), &MemStore{}, injected(t, inj))
		led, s, h := drive(t, c, srv, "s1", driveOpts{hooks: 6})
		verifyComplete(t, led, s, h, "s1", lineCount)
	})
}

// Records reordered inside a window of 4 and duplicated. The client has no reorder buffer: a record
// that arrives below the applied seq is dropped. So the view may skip records, but its seqs only
// ever increase, nothing repeats, and every applied hook is one the daemon acknowledged.
func TestChaosReorder(t *testing.T) {
	Leaks(t)
	skipped := 0
	Each(t, func(t *testing.T, r *rand.Rand) {
		state := t.TempDir()
		srv := InProcess(t, state, nil)
		inj := NewInjector(r, 4, 0.2)
		c := NewClient(t, Unix(state), &MemStore{}, injected(t, inj))
		led, s, h := drive(t, c, srv, "s1", driveOpts{hooks: 6})
		if s.Err() != nil {
			t.Fatal(s.Err())
		}
		if why := led.Check(false); why != "" {
			t.Fatal(why)
		}
		if i := subsequenceMiss(led.Texts(journal.KindHook), h.Acked("s1")); i >= 0 {
			t.Fatalf("applied hook %q was never acknowledged", led.Texts(journal.KindHook)[i])
		}
		if why := led.Check(true); why != "" {
			skipped++
		}
	})
	if skipped == 0 && len(Seeds(t)) > 1 {
		t.Fatal("reordering never made the client drop a late record")
	}
}
