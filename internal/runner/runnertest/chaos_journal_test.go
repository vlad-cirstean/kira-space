package runnertest

import (
	"context"
	"errors"
	"fmt"
	"io"
	"log/slog"
	"math/rand/v2"
	"os"
	"path/filepath"
	"sync/atomic"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/journal"
)

// Torn writes, partial writes and failed fsyncs under the journal: every record whose append
// returned success is recovered exactly once and in order, and nothing else is.
func TestChaosJournalFaults(t *testing.T) {
	Leaks(t)
	Each(t, func(t *testing.T, r *rand.Rand) {
		dir := filepath.Join(t.TempDir(), "j")
		ffs := NewFS(journal.OS, r)
		ffs.Chaos(0.08, 0.08)
		j, err := journal.OpenSession(dir, journal.SessionOptions{FS: ffs, SegmentSize: 2 << 10, OutputRetain: -1, SyncInterval: -1})
		if err != nil {
			t.Fatal(err)
		}
		kinds := []journal.Kind{journal.KindOutput, journal.KindLine, journal.KindHook}
		var acked []string
		for i := range 300 {
			p := fmt.Sprintf("payload-%d", i)
			if _, err := j.Append(kinds[r.IntN(len(kinds))], []byte(p)); err == nil {
				acked = append(acked, p)
			}
		}
		ffs.Chaos(0, 0)
		_ = j.Close()
		torn, _, syncFail := ffs.Counts()
		if torn+syncFail == 0 {
			t.Fatal("no fault injected")
		}
		j2, err := journal.OpenSession(dir, journal.SessionOptions{OutputRetain: -1, SyncInterval: -1})
		if err != nil {
			t.Fatalf("recover: %v", err)
		}
		defer j2.Close()
		rd, err := j2.Read(1)
		if err != nil {
			t.Fatal(err)
		}
		defer rd.Close()
		var got []string
		var last uint64
		for {
			rec, err := rd.Next()
			if errors.Is(err, io.EOF) {
				break
			}
			if err != nil {
				t.Fatal(err)
			}
			if rec.Seq != last+1 {
				t.Fatalf("seq %d after %d", rec.Seq, last)
			}
			last = rec.Seq
			if rec.Kind != journal.KindGap {
				got = append(got, string(rec.Payload))
			}
		}
		// A failed fsync after a successful write leaves the record in the journal although
		// Append errored; acked must be an in-order subsequence of what recovered.
		if i := subsequenceMiss(acked, got); i >= 0 {
			t.Fatalf("acked record %q (#%d of %d) missing or out of order; recovered %d records", acked[i], i, len(acked), len(got))
		}
		if len(got) > len(acked)+syncFail {
			t.Fatalf("recovered %d records, only %d acked and %d fsync failures", len(got), len(acked), syncFail)
		}
	})
}

// subsequenceMiss is the index of the first element of want that is not found, in order, in got;
// -1 when want is a subsequence of got.
func subsequenceMiss(want, got []string) int {
	j := 0
	for i, w := range want {
		for j < len(got) && got[j] != w {
			j++
		}
		if j == len(got) {
			return i
		}
		j++
	}
	return -1
}

// Journal write faults under a live daemon: whatever the agent output loses, no seq repeats or
// reorders, every hook the daemon answered 200 reaches the desktop once, and the session still
// ends.
func TestChaosJournalDaemon(t *testing.T) {
	Leaks(t)
	Each(t, func(t *testing.T, r *rand.Rand) {
		state := t.TempDir()
		ffs := NewFS(journal.OS, r)
		srv := InProcess(t, state, func(c *daemon.ServerConfig) { c.Sessions.Journal.FS = ffs })
		c := NewClient(t, Unix(state), &MemStore{}, nil)
		led, s, h := drive(t, c, srv, "s1", driveOpts{hooks: 6, lenient: true, afterStart: func() { ffs.Chaos(0.03, 0.03) }})
		if s.Err() != nil {
			t.Fatal(s.Err())
		}
		if why := led.Check(false); why != "" {
			t.Fatal(why)
		}
		got := led.Texts(journal.KindHook)
		if i := subsequenceMiss(h.Acked("s1"), got); i >= 0 {
			t.Fatalf("hook %d answered 200 but not applied: applied %d of %d", i, len(got), len(h.Acked("s1")))
		}
	})
}

// A full disk pauses the agent instead of losing output: the child blocks on its write, the
// session reports paused, and once space returns every line arrives in order with no hole.
func TestChaosFullDisk(t *testing.T) {
	Leaks(t)
	Each(t, func(t *testing.T, r *rand.Rand) {
		state := t.TempDir()
		ffs := NewFS(journal.OS, r)
		received := &hookSeen{}
		srv := InProcess(t, state, func(c *daemon.ServerConfig) {
			c.Sessions.Journal.FS = ffs
			c.Sessions.Journal.RetryInitial, c.Sessions.Journal.RetryMax = 2*time.Millisecond, 10*time.Millisecond
			c.Log = slog.New(received)
		})
		c := NewClient(t, Unix(state), &MemStore{}, nil)
		ffs.FillAfter(int64(60 + r.IntN(300))) // below the journal bytes the 30 lines write
		led, s, h := openAndFill(t, c, srv, ffs, received)
		verifyComplete(t, led, s, h, "s1", lineCount)
		if _, full, _ := ffs.Counts(); full == 0 {
			t.Fatal("the disk never filled")
		}
	})
}

// openAndFill runs the line session while the disk is full, checks the pause is visible and the
// output stops, then frees the disk.
func openAndFill(t *testing.T, c *client.Client, srv *daemon.Server, ffs *FS, received *hookSeen) (*Ledger, *client.Session, *Hooks) {
	t.Helper()
	ctx := t.Context()
	if _, err := c.Start(ctx, PipeSpec("s1", lineScript(lineCount))); err != nil {
		t.Fatal(err)
	}
	led := &Ledger{}
	s, err := c.Open("s1", led)
	if err != nil {
		t.Fatal(err)
	}
	sess, _ := srv.Manager().Session("s1")
	WaitFor(t, 20*time.Second, "paused session", func() bool { return sess.Info().Paused })
	// While paused the child is blocked: the journal stops growing.
	before := sess.Info().LastSeq
	time.Sleep(60 * time.Millisecond)
	if after := sess.Info().LastSeq; after != before {
		t.Fatalf("journal grew from seq %d to %d while the disk was full", before, after)
	}
	h := NewHooks(srv.HooksSockPath(), srv.HookToken)
	t.Cleanup(h.Close)
	posted := postHooks(h, "s1", 1, true) // blocks inside the daemon until space returns
	// Heal only once the daemon holds the hook: a hook that arrives after the child ended is 410.
	WaitFor(t, 20*time.Second, "hook to reach the daemon", received.Seen)
	ffs.Heal()
	WaitFor(t, 30*time.Second, "session to end", func() bool {
		select {
		case <-s.Done():
			return true
		default:
			return false
		}
	})
	if err := <-posted; err != nil {
		t.Fatal(err)
	}
	return led, s, h
}

// A torn tail on the journal of a stopped daemon is cut on restart: what the desktop reads
// afterwards is an exact prefix of what was written, then the session ends as lost, and a second
// restart changes nothing.
func TestChaosTornTail(t *testing.T) {
	Leaks(t)
	Each(t, func(t *testing.T, r *rand.Rand) {
		state := t.TempDir()
		srv := InProcess(t, state, nil)
		c := NewClient(t, Unix(state), &MemStore{}, nil)
		led, s, _ := drive(t, c, srv, "s1", driveOpts{})
		if s.Err() != nil {
			t.Fatal(s.Err())
		}
		full := led.Texts(journal.KindLine)
		c.Close()
		if err := srv.Close(); err != nil {
			t.Fatal(err)
		}
		tearTail(t, r, filepath.Join(state, "journal", "s1", "output"), filepath.Join(state, "journal", "s1", "events"))
		// The session meta says exited, so restart keeps its journal as is; fetch it afresh.
		first := replayAfterRestart(t, state)
		second := replayAfterRestart(t, state)
		if fmt.Sprint(first) != fmt.Sprint(second) {
			t.Fatalf("recovery is not idempotent:\n%v\n%v", first, second)
		}
		if len(first) > len(full) || fmt.Sprint(first) != fmt.Sprint(full[:len(first)]) {
			t.Fatalf("recovered lines %v are not a prefix of %v", first, full)
		}
	})
}

// tearTail cuts or garbles the end of the newest segment of the first log dir that has one.
func tearTail(t *testing.T, r *rand.Rand, dirs ...string) {
	t.Helper()
	for _, dir := range dirs {
		ents, err := os.ReadDir(dir)
		if err != nil || len(ents) == 0 {
			continue
		}
		var segs []string
		for _, e := range ents {
			if filepath.Ext(e.Name()) == ".seg" {
				segs = append(segs, filepath.Join(dir, e.Name()))
			}
		}
		if len(segs) == 0 {
			continue
		}
		path := segs[len(segs)-1]
		fi, err := os.Stat(path)
		if err != nil || fi.Size() < 8 {
			continue
		}
		switch r.IntN(3) {
		case 0: // cut mid-record
			if err := os.Truncate(path, fi.Size()-1-int64(r.IntN(int(min(fi.Size()-1, 40))))); err != nil {
				t.Fatal(err)
			}
		case 1: // garbage after the last record
			f, err := os.OpenFile(path, os.O_APPEND|os.O_WRONLY, 0)
			if err != nil {
				t.Fatal(err)
			}
			junk := make([]byte, 1+r.IntN(30))
			for i := range junk {
				junk[i] = byte(r.IntN(256))
			}
			_, _ = f.Write(junk)
			_ = f.Close()
		default: // flip a byte in the last 40
			f, err := os.OpenFile(path, os.O_RDWR, 0)
			if err != nil {
				t.Fatal(err)
			}
			off := fi.Size() - 1 - int64(r.IntN(int(min(fi.Size()-1, 40))))
			b := make([]byte, 1)
			_, _ = f.ReadAt(b, off)
			b[0] ^= 0xff
			_, _ = f.WriteAt(b, off)
			_ = f.Close()
		}
		return
	}
}

// replayAfterRestart starts a daemon on state, reads session s1 from seq 1 through a fresh
// client, and stops the daemon. It returns the line texts.
func replayAfterRestart(t *testing.T, state string) []string {
	t.Helper()
	// No login-shell probe: its fork holds the state lock until it execs, and the next replay
	// starts right after this one closes.
	srv, err := daemon.Start(daemon.ServerConfig{State: state, Version: "chaos", UserEnv: loginshell.NewUserEnv(loginshell.UserEnvOptions{})})
	if err != nil {
		t.Fatal(err)
	}
	defer srv.Close()
	c := client.New(client.Config{Transport: Unix(state), Store: &MemStore{}, Options: client.Options{KiraVersion: "chaos"}})
	defer c.Close()
	led := &Ledger{}
	s, err := c.Open("s1", led)
	if err != nil {
		t.Fatal(err)
	}
	WaitFor(t, 20*time.Second, "replay to end", func() bool {
		select {
		case <-s.Done():
			return true
		default:
			return false
		}
	})
	// Junk behind the exit record reads as corruption, which recovery marks with one gap.
	es := led.Entries()
	if n := len(es); n > 1 && es[n-1].Gap != nil && es[n-2].Exit != nil && es[n-1].Seq > es[n-2].Seq {
		es = es[:n-1]
	}
	if why := (&Ledger{entries: es}).Check(false); why != "" {
		t.Fatal(why)
	}
	return led.Texts(journal.KindLine)
}

// hookSeen is a slog handler that notes the daemon's "hook received" record.
type hookSeen struct{ n atomic.Int32 }

func (h *hookSeen) Enabled(context.Context, slog.Level) bool { return true }
func (h *hookSeen) Handle(_ context.Context, r slog.Record) error {
	if r.Message == "hook received" {
		h.n.Add(1)
	}
	return nil
}
func (h *hookSeen) WithAttrs([]slog.Attr) slog.Handler { return h }
func (h *hookSeen) WithGroup(string) slog.Handler      { return h }
func (h *hookSeen) Seen() bool                         { return h.n.Load() > 0 }
