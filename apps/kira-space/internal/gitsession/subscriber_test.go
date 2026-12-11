package gitsession

import (
	"sync/atomic"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// A burst to a subscriber whose first delivery is held yields far fewer deliver calls than signals;
// the count depends on scheduling.
func TestSubscriber_BurstCoalescesFarBelowSignalCount(t *testing.T) {
	t.Parallel()
	delivered := make(chan Event, 100)
	blockFirst := make(chan struct{})
	var unblocked atomic.Bool

	s := newSubscriber("repo-1", func(ev Event) {
		if !unblocked.Load() {
			<-blockFirst
		}
		delivered <- ev
	})
	defer s.close()

	const n = 200
	for i := 0; i < n; i++ {
		if i%2 == 0 {
			s.note(gitclient.SignalRefsChanged)
		} else {
			s.note(gitclient.SignalWorktreeChanged)
		}
	}

	unblocked.Store(true)
	close(blockFirst)

	var got []Event
	quiet := time.NewTimer(300 * time.Millisecond)
	defer quiet.Stop()
collect:
	for {
		select {
		case ev := <-delivered:
			got = append(got, ev)
			if !quiet.Stop() {
				<-quiet.C
			}
			quiet.Reset(300 * time.Millisecond)
		case <-quiet.C:
			break collect
		}
	}

	if len(got) == 0 {
		t.Fatal("no deliveries arrived for a burst of 200 signals")
	}
	if len(got) >= n {
		t.Fatalf("got %d deliver calls for a burst of %d signals, want far fewer (coalesced)", len(got), n)
	}
}

// TestSubscriber_SlowSubscriberDoesNotDelayAnother: a stuck subscriber must not stall another.
func TestSubscriber_SlowSubscriberDoesNotDelayAnother(t *testing.T) {
	t.Parallel()
	block := make(chan struct{})
	slow := newSubscriber("repo-1", func(Event) { <-block })
	defer slow.close()

	fastDelivered := make(chan Event, 1)
	fast := newSubscriber("repo-1", func(ev Event) { fastDelivered <- ev })
	defer fast.close()

	slow.note(gitclient.SignalRefsChanged)
	fast.note(gitclient.SignalRefsChanged)

	select {
	case ev := <-fastDelivered:
		if ev.Kind != string(gitclient.SignalRefsChanged) {
			t.Fatalf("Kind = %q, want refsChanged", ev.Kind)
		}
	case <-time.After(2 * time.Second):
		t.Fatal("fast subscriber's delivery never arrived — a stuck subscriber stalled another")
	}
}

func TestSubscriber_CloseStopsFurtherDelivery(t *testing.T) {
	t.Parallel()
	var calls int32
	s := newSubscriber("repo-1", func(Event) { atomic.AddInt32(&calls, 1) })
	s.note(gitclient.SignalRefsChanged)
	testx.WaitUntil(t, 5*time.Second, func() bool { return atomic.LoadInt32(&calls) == 1 })
	// Parked again: close then wins the select against any later wake.
	testx.WaitBlocked(t, 5*time.Second, "select", "(*subscriber).run", 1)
	s.close()

	s.note(gitclient.SignalWorktreeChanged)
	// Absence window: a delivery after close would show within it.
	time.Sleep(20 * time.Millisecond)

	if got := atomic.LoadInt32(&calls); got != 1 {
		t.Fatalf("deliver calls = %d, want exactly 1 (before close)", got)
	}
}
