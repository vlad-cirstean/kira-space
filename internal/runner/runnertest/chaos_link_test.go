package runnertest

import (
	"math/rand/v2"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// linkScenario runs one session over a link whose first dials carry random faults of kinds, and
// returns how many faults fired.
func linkScenario(t *testing.T, r *rand.Rand, faulty int, jitter time.Duration, kinds ...Kind) int {
	t.Helper()
	state := t.TempDir()
	srv := InProcess(t, state, nil)
	ft := Faulty(Unix(state), r, faulty, jitter, kinds...)
	c := NewClient(t, ft, &MemStore{}, nil)
	led, s, h := drive(t, c, srv, "s1", driveOpts{hooks: 6})
	verifyComplete(t, led, s, h, "s1", lineCount)
	t.Logf("dials=%d fired=%d", ft.Dials(), ft.Fired())
	return ft.Fired()
}

// eachKind runs the link scenario per fault kind over every seed, and requires that the
// injector really fired in at least one seed.
func eachKind(t *testing.T, name string, faulty int, jitter time.Duration, kinds ...Kind) {
	t.Run(name, func(t *testing.T) {
		fired := 0
		Each(t, func(t *testing.T, r *rand.Rand) { fired += linkScenario(t, r, faulty, jitter, kinds...) })
		if fired == 0 && len(Seeds(t)) > 1 {
			t.Fatalf("%s never fired in any seed", name)
		}
	})
}

// Drop, half-close, truncation and partition on the runner link: after each the client redials,
// reattaches from its last seq, and the desktop still sees every record once and in order.
func TestChaosLink(t *testing.T) {
	Leaks(t)
	eachKind(t, "cut", 3, 0, KindCut)
	eachKind(t, "truncate", 3, 0, KindTruncate)
	eachKind(t, "halfclose", 3, 0, KindHalfClose)
	eachKind(t, "partition", 2, 0, KindPartition)
	eachKind(t, "mixed", 5, 0, KindCut, KindTruncate, KindHalfClose, KindPartition)
}

// Jitter on every read and write: slow, but nothing is lost or reordered.
func TestChaosDelay(t *testing.T) {
	Leaks(t)
	Some(t, 8, func(t *testing.T, r *rand.Rand) { linkScenario(t, r, 0, 6*time.Millisecond, KindNone) })
}

// A 200 ms jitter ceiling, as the plan states, on a short run.
func TestChaosDelayMax(t *testing.T) {
	Leaks(t)
	Some(t, 1, func(t *testing.T, r *rand.Rand) {
		state := t.TempDir()
		srv := InProcess(t, state, nil)
		c := NewClient(t, Faulty(Unix(state), r, 0, 200*time.Millisecond, KindNone), &MemStore{}, nil)
		led, s, h := drive(t, c, srv, "s1", driveOpts{})
		verifyComplete(t, led, s, h, "s1", lineCount)
	})
}

// One flipped byte in the handshake: the codec rejects it (redial) or the flip lands in a value
// the runner accepts, or it reads as a protocol refusal. Never a panic, never a hang, and a clean
// client still works afterwards.
func TestChaosByteFlip(t *testing.T) {
	Leaks(t)
	probe := t.TempDir()
	InProcess(t, probe, nil)
	cnt := &Counting{Transport: Unix(probe)}
	conn, err := client.Dial(t.Context(), cnt, client.Options{KiraVersion: "chaos"})
	if err != nil {
		t.Fatal(err)
	}
	_ = conn.Close()
	// The frame length bytes sit at write offset len(Magic) and read offset 0; flipping one makes
	// the peer wait for bytes that never come until the handshake timeout.
	wr, rd := cnt.WroteBytes-8, cnt.ReadBytes // minus the smux SYN written right after the handshake
	Each(t, func(t *testing.T, r *rand.Rand) {
		state := t.TempDir()
		srv := InProcess(t, state, nil)
		p := Plan{Kind: KindFlip, OnWrite: r.IntN(2) == 0}
		if p.OnWrite {
			p.After = r.IntN(wr)
			if p.After == len(proto.Magic) {
				p.After++
			}
		} else if p.After = r.IntN(rd); p.After == 0 {
			p.After++
		}
		ft := &Transport{Inner: Unix(state), Seed: r.Uint64(), Plans: func(n int) Plan {
			if n == 0 {
				return p
			}
			return Plan{}
		}}
		c := NewClient(t, ft, &MemStore{}, nil)
		WaitFor(t, 30*time.Second, "client to settle", func() bool {
			st, _ := c.State()
			return st == client.StateConnected || st == client.StateFailed
		})
		if st, err := c.State(); st == client.StateFailed {
			var rej *proto.RejectError
			if !asReject(err, &rej) {
				t.Fatalf("failed with %v, want a handshake refusal (plan %s)", err, p)
			}
			return
		}
		led, s, h := drive(t, c, srv, "s1", driveOpts{hooks: 3})
		verifyComplete(t, led, s, h, "s1", lineCount)
	})
}
