package runnertest

import (
	"context"
	"errors"
	"fmt"
	"math/rand/v2"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/journal"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/testx"
)

type fakeClock struct {
	mu sync.Mutex
	t  time.Time
}

func (c *fakeClock) Now() time.Time {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.t
}

func (c *fakeClock) Advance(d time.Duration) {
	c.mu.Lock()
	c.t = c.t.Add(d)
	c.mu.Unlock()
}

func done(s *client.Session) bool {
	select {
	case <-s.Done():
		return true
	default:
		return false
	}
}

// The daemon's idle clock jumps forward 2 h and back 1 h under a live session and an attached
// client: no early idle exit, seqs stay dense, replay order never depends on time. Only once
// nothing is live and the clock moves past the idle timeout does it exit.
func TestChaosClockJump(t *testing.T) {
	Leaks(t)
	state := t.TempDir()
	clk := &fakeClock{t: time.Unix(1_800_000_000, 0)}
	srv := InProcess(t, state, func(c *daemon.ServerConfig) {
		c.Now, c.IdleTimeout = clk.Now, 2*time.Second
		c.Sessions.Now = clk.Now
	})
	c := NewClient(t, Unix(state), &MemStore{}, nil)
	if _, err := c.Start(t.Context(), proto.SpawnSpec{Session: "s1", Mode: proto.ModePipe, Argv: []string{"cat"}}); err != nil {
		t.Fatal(err)
	}
	led := &Ledger{}
	s, err := c.Open("s1", led)
	if err != nil {
		t.Fatal(err)
	}
	say := func(line string) {
		t.Helper()
		if err := s.Input([]byte(line + "\n")); err != nil {
			t.Fatal(err)
		}
		WaitFor(t, 10*time.Second, "echo of "+line, func() bool { return led.Saw(line) })
	}
	say("before")
	for _, jump := range []time.Duration{2 * time.Hour, -time.Hour} {
		clk.Advance(jump)
		time.Sleep(700 * time.Millisecond) // several idle ticks at the fake time
		if srv.IdleExited() {
			t.Fatalf("daemon idle-exited under a live session after a %s jump", jump)
		}
		say(fmt.Sprintf("after %s", jump))
	}
	if err := s.CloseInput(); err != nil {
		t.Fatal(err)
	}
	WaitFor(t, 10*time.Second, "exit", func() bool { return done(s) })
	if why := led.Check(true); why != "" {
		t.Fatal(why)
	}
	c.Close()
	time.Sleep(700 * time.Millisecond)
	if srv.IdleExited() {
		t.Fatal("daemon idle-exited with no clock movement")
	}
	clk.Advance(5 * time.Second)
	WaitFor(t, 10*time.Second, "idle exit", srv.IdleExited)
}

// A client whose proto range excludes the runner's is refused: a failed state naming the reason,
// open sessions end, Wait returns the error at once. A range that includes it connects.
func TestChaosVersionMismatch(t *testing.T) {
	Leaks(t)
	state := t.TempDir()
	InProcess(t, state, nil)
	for _, tc := range []struct {
		name        string
		proto, min  uint
		wantFailure bool
	}{
		{"future proto only", 99, 99, true},
		{"min above runner", 100, 2, true},
		{"range includes runner", 99, 1, false},
	} {
		t.Run(tc.name, func(t *testing.T) {
			c := NewClient(t, Unix(state), &MemStore{}, func(cfg *client.Config) {
				cfg.Options.Proto, cfg.Options.MinProto = tc.proto, tc.min
			})
			ctx, cancel := context.WithTimeout(t.Context(), 10*time.Second)
			defer cancel()
			conn, err := c.Wait(ctx)
			if !tc.wantFailure {
				if err != nil || conn.Info().Proto != proto.CurrentProto {
					t.Fatalf("Wait = %v, %v; want a connection", conn, err)
				}
				return
			}
			var rej *proto.RejectError
			if !errors.As(err, &rej) || !strings.Contains(rej.Reason, "not supported") {
				t.Fatalf("Wait = %v, want a handshake refusal", err)
			}
			if st, _ := c.State(); st != client.StateFailed {
				t.Fatalf("state %s, want failed", st)
			}
			if _, err := c.Open("x", &Ledger{}); !errors.As(err, &rej) {
				t.Fatalf("Open = %v, want the refusal", err)
			}
		})
	}
}

func isDone(s *client.Session) bool {
	select {
	case <-s.Done():
		return true
	default:
		return false
	}
}

// Two desktops attach the same live session at once, 50 times over. Each time exactly one wins:
// its ledger is dense through the exit. The other is superseded with a dense prefix.
func TestChaosConcurrentAttach(t *testing.T) {
	Leaks(t)
	Some(t, 1, func(t *testing.T, r *rand.Rand) {
		state := t.TempDir()
		// 100 streams on a loaded machine: a short drain grace would cut a slow pump and drop the
		// lines of a child that already exited cleanly.
		InProcess(t, state, func(c *daemon.ServerConfig) { c.Sessions.DrainGrace = 20 * time.Second })
		a := NewClient(t, Unix(state), &MemStore{}, nil)
		b := NewClient(t, Unix(state), &MemStore{}, nil)
		const sessions = 50
		script := `read go; i=0; while [ $i -lt 40 ]; do echo l$i; i=$((i+1)); sleep 0.01; done`
		var wg sync.WaitGroup
		type pair struct {
			la, lb *Ledger
			sa, sb *client.Session
		}
		out := make([]pair, sessions)
		jitter := make([]time.Duration, sessions)
		for i := range jitter {
			jitter[i] = time.Duration(r.IntN(3000)) * time.Microsecond
		}
		for i := range sessions {
			id := fmt.Sprintf("c%d", i)
			if _, err := a.Start(t.Context(), PipeSpec(id, script)); err != nil {
				t.Fatal(err)
			}
		}
		start := make(chan struct{})
		for i := range sessions {
			id := fmt.Sprintf("c%d", i)
			out[i] = pair{la: &Ledger{}, lb: &Ledger{}}
			wg.Add(2)
			go func() {
				defer wg.Done()
				<-start
				out[i].sa, _ = a.Open(id, out[i].la)
			}()
			go func() {
				defer wg.Done()
				<-start
				time.Sleep(jitter[i])
				out[i].sb, _ = b.Open(id, out[i].lb)
			}()
		}
		close(start)
		wg.Wait()
		// Both attach streams are in place once one side of a pair was superseded; now the agents
		// run.
		testx.WaitUntil(t, 30*time.Second, func() bool {
			for _, p := range out {
				if p.sa != nil && p.sb != nil && !isDone(p.sa) && !isDone(p.sb) {
					return false
				}
			}
			return true
		})
		for i, p := range out {
			if err := p.sa.Input([]byte("go\n")); err != nil {
				t.Fatalf("session %d: %v", i, err)
			}
		}
		for i, p := range out {
			if p.sa == nil || p.sb == nil {
				t.Fatalf("session %d: an Open failed", i)
			}
			winners := 0
			for _, side := range []struct {
				s *client.Session
				l *Ledger
			}{{p.sa, p.la}, {p.sb, p.lb}} {
				select {
				case <-side.s.Done():
				case <-time.After(30 * time.Second):
					t.Fatalf("session %d: an attach never ended", i)
				}
				if why := side.l.Check(true); why != "" {
					t.Fatalf("session %d: %s", i, why)
				}
				switch {
				case side.s.Err() == nil:
					winners++
					if n := len(side.l.Texts(journal.KindLine)); n != 40 || len(side.l.Exits()) != 1 {
						t.Fatalf("session %d: winner saw %d lines and %d exits", i, n, len(side.l.Exits()))
					}
				case !errors.Is(side.s.Err(), client.ErrSuperseded):
					t.Fatalf("session %d: attach ended with %v", i, side.s.Err())
				}
			}
			if winners != 1 {
				t.Fatalf("session %d: %d winners, want 1 (a: %d records err %v, b: %d records err %v)", i, winners, p.la.Count(), p.sa.Err(), p.lb.Count(), p.sb.Err())
			}
		}
	})
}

// A desktop that reads 1 KiB/s while an agent writes 50 MiB: the agent is not held back, the
// daemon's memory stays bounded and its disk stays within retention, a neighbouring session keeps
// flowing, and hooks posted during the flood all survive for the next desktop to replay.
func TestChaosSlowConsumer(t *testing.T) {
	Leaks(t)
	p := StartProc(t)
	fast := NewClient(t, p.Transport(), &MemStore{}, nil)
	ctx, cancel := context.WithTimeout(t.Context(), 4*time.Minute)
	defer cancel()
	if _, err := fast.Start(ctx, proto.SpawnSpec{
		Session: "heavy", Mode: proto.ModePTY, Cols: 200, Rows: 50,
		Argv: []string{"sh", "-c", `dd if=/dev/zero bs=1048576 count=50 2>/dev/null | tr '\0' a`},
	}); err != nil {
		t.Fatal(err)
	}
	pid, err := p.Pid()
	if err != nil {
		t.Fatal(err)
	}
	base, err := RSS(pid)
	if err != nil {
		t.Fatal(err)
	}
	slow := NewClient(t, &Transport{Inner: p.Transport(), Plans: func(int) Plan { return Plan{ReadRate: 1024} }}, &MemStore{}, nil)
	slowLedger := &Ledger{}
	if _, err := slow.Open("heavy", slowLedger); err != nil {
		t.Fatal(err)
	}
	// A neighbour that must keep flowing while the slow reader stalls.
	if _, err := fast.Start(ctx, PipeSpec("light", lineScript(lineCount))); err != nil {
		t.Fatal(err)
	}
	light := &Ledger{}
	ls, err := fast.Open("light", light)
	if err != nil {
		t.Fatal(err)
	}
	h := p.Hooks(t, fast)
	posted := postHooks(h, "heavy", 20, true)
	WaitFor(t, 60*time.Second, "neighbour to finish", func() bool { return done(ls) })
	if why := light.Check(true); why != "" {
		t.Fatal(why)
	}
	if err := <-posted; err != nil {
		t.Fatal(err)
	}
	WaitFor(t, 3*time.Minute, "the agent to finish despite the slow reader", func() bool {
		list, err := fast.List(ctx)
		if err != nil {
			return false
		}
		for _, s := range list {
			if s.Session == "heavy" {
				return !s.Running
			}
		}
		return false
	})
	if slowLedger.Count() > 2000 {
		t.Fatalf("the slow reader got %d records; it was not slow", slowLedger.Count())
	}
	rss, err := RSS(pid)
	if err != nil {
		t.Fatal(err)
	}
	const rssGrowth = 160 << 20
	if rss > base+rssGrowth {
		t.Fatalf("daemon RSS grew from %d to %d MiB", base>>20, rss>>20)
	}
	size := dirSize(filepath.Join(p.State, "journal", "heavy"))
	t.Logf("daemon RSS %d -> %d MiB, heavy journal %d MiB, slow reader got %d records", base>>20, rss>>20, size>>20, slowLedger.Count())
	if size > 24<<20 {
		t.Fatalf("heavy journal is %d MiB; retention holds 8 MiB of output", size>>20)
	}
	slow.Close()

	// The next desktop replays: retention gap, every hook once in order, one exit.
	replay := NewClient(t, p.Transport(), &MemStore{}, nil)
	rl := &Ledger{}
	rs, err := replay.Open("heavy", rl)
	if err != nil {
		t.Fatal(err)
	}
	WaitFor(t, 2*time.Minute, "replay", func() bool { return done(rs) })
	if why := rl.Check(false); why != "" {
		t.Fatal(why)
	}
	if why := rl.HooksDelivered(h.Acked("heavy")); why != "" {
		t.Fatal(why)
	}
	if len(rl.Exits()) != 1 || len(rl.Gaps()) == 0 {
		t.Fatalf("replay has %d exits and %d gaps, want 1 exit and a retention gap", len(rl.Exits()), len(rl.Gaps()))
	}
}

func dirSize(dir string) int64 {
	var n int64
	_ = filepath.WalkDir(dir, func(_ string, d os.DirEntry, err error) error {
		if err == nil && !d.IsDir() {
			if fi, err := d.Info(); err == nil {
				n += fi.Size()
			}
		}
		return nil
	})
	return n
}

// Connect, run a session, forget it and disconnect, twenty times: the daemon's goroutine and
// descriptor counts return to where they started, and no agent process remains.
func TestChaosDaemonLeaks(t *testing.T) {
	Leaks(t)
	t.Setenv(daemon.DebugEnv, "1")
	p := StartProc(t)
	first := NewClient(t, p.Transport(), &MemStore{}, nil)
	ctx, cancel := context.WithTimeout(t.Context(), 2*time.Minute)
	defer cancel()
	if _, err := first.Wait(ctx); err != nil {
		t.Fatal(err)
	}
	first.Close()
	var base *proto.DebugInfo
	WaitFor(t, 10*time.Second, "daemon to settle", func() bool {
		base = Stats(t, p.Transport())
		return base.Live == 0
	})
	var groups []int
	for i := range 20 {
		c := NewClient(t, p.Transport(), &MemStore{}, nil)
		id := fmt.Sprintf("leak%d", i)
		mode := proto.ModePipe
		if i%2 == 1 {
			mode = proto.ModePTY
		}
		if _, err := c.Start(ctx, proto.SpawnSpec{Session: id, Mode: mode, Argv: []string{"sh", "-c", "echo hi; sleep 0.05"}, Cols: 80, Rows: 24}); err != nil {
			t.Fatal(err)
		}
		groups = append(groups, ChildPgid(p.State, id))
		s, err := c.Open(id, &Ledger{})
		if err != nil {
			t.Fatal(err)
		}
		WaitFor(t, 20*time.Second, id+" to end", func() bool { return done(s) })
		if err := s.Forget(ctx); err != nil {
			t.Fatal(err)
		}
		c.Close()
	}
	var now *proto.DebugInfo
	WaitFor(t, 20*time.Second, "descriptor and goroutine counts to return", func() bool {
		now = Stats(t, p.Transport())
		return now.FDs <= base.FDs+1 && now.Goroutines <= base.Goroutines+2 && now.Sessions == 0
	})
	t.Logf("daemon fds %d -> %d, goroutines %d -> %d", base.FDs, now.FDs, base.Goroutines, now.Goroutines)
	NoStrayGroups(t, groups)
}
