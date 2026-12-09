package runnertest

import (
	"bufio"
	"context"
	"fmt"
	"math/rand/v2"
	"os"
	"os/exec"
	"path/filepath"
	"strconv"
	"syscall"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/journal"
)

// kill -9 of the daemon in the middle of a stream. The next redial starts a daemon that reloads
// the journals, ends the orphaned agent as lost and kills its group. The desktop view stays dense,
// every hook the dead daemon answered 200 still arrives once and in order, and no agent process
// survives.
func TestChaosKillDaemon(t *testing.T) {
	Leaks(t)
	Some(t, 6, func(t *testing.T, r *rand.Rand) {
		p := StartProc(t)
		c := NewClient(t, p.Transport(), &MemStore{}, nil)
		ctx, cancel := context.WithTimeout(t.Context(), 60*time.Second)
		defer cancel()
		const id = "s1"
		if _, err := c.Start(ctx, PipeSpec(id, lineScript(600))); err != nil {
			t.Fatal(err)
		}
		led := &Ledger{}
		s, err := c.Open(id, led)
		if err != nil {
			t.Fatal(err)
		}
		h := p.Hooks(t, c)
		posted := make(chan struct{})
		go func() { // posts until the daemon dies
			defer close(posted)
			for i := 0; h.Post(id, HookBody(id, i)) == nil; i++ {
				time.Sleep(3 * time.Millisecond)
			}
		}()
		WaitFor(t, 20*time.Second, "output", func() bool { return led.Count() >= 5+r.IntN(40) })
		pgids := p.Pgids()
		if len(pgids) != 1 {
			t.Fatalf("agent groups %v, want one", pgids)
		}
		p.Kill(t)
		select {
		case <-s.Done():
		case <-ctx.Done():
			t.Fatalf("session never ended after the daemon restart; applied %d", led.Count())
		}
		<-posted
		if s.Err() != nil {
			t.Fatalf("session error: %v", s.Err())
		}
		if why := led.Check(true); why != "" {
			t.Fatal(why)
		}
		if ex := led.Exits(); len(ex) != 1 || !ex[0].Lost {
			t.Fatalf("exit records %+v, want one lost exit", ex)
		}
		got := led.Texts(journal.KindHook)
		if i := subsequenceMiss(h.Acked(id), got); i >= 0 {
			t.Fatalf("hook %d was answered 200 and is missing after the restart: %d acked, %d applied", i, len(h.Acked(id)), len(got))
		}
		NoStrayGroups(t, pgids)
	})
}

// kill -9 of one agent's process group: its session ends once with the signal, a neighbour
// session is untouched, and nothing is left in the killed group.
func TestChaosKillAgent(t *testing.T) {
	Leaks(t)
	Some(t, 8, func(t *testing.T, r *rand.Rand) {
		state := t.TempDir()
		srv := InProcess(t, state, nil)
		c := NewClient(t, Unix(state), &MemStore{}, nil)
		ctx := t.Context()
		bystanderScript, release := holdOpen(t, lineScript(lineCount*2))
		for _, id := range []string{"victim", "bystander"} {
			script := lineScript(lineCount * 2)
			if id == "bystander" {
				script = bystanderScript
			}
			if _, err := c.Start(ctx, PipeSpec(id, script)); err != nil {
				t.Fatal(err)
			}
		}
		victim, bystander := &Ledger{}, &Ledger{}
		sv, err := c.Open("victim", victim)
		if err != nil {
			t.Fatal(err)
		}
		sb, err := c.Open("bystander", bystander)
		if err != nil {
			t.Fatal(err)
		}
		h := NewHooks(srv.HooksSockPath(), srv.HookToken())
		t.Cleanup(h.Close)
		posted := postHooks(h, "bystander", 10, true)
		WaitFor(t, 20*time.Second, "victim output", func() bool { return victim.Count() >= 3+r.IntN(30) })
		pgid := ChildPgid(state, "victim")
		if pgid <= 0 {
			t.Fatal("no victim pid")
		}
		if err := syscall.Kill(-pgid, syscall.SIGKILL); err != nil {
			t.Fatal(err)
		}
		postErr := <-posted
		release()
		for _, s := range []interface{ Done() <-chan struct{} }{sv, sb} {
			select {
			case <-s.Done():
			case <-time.After(30 * time.Second):
				t.Fatal("a session never ended")
			}
		}
		if postErr != nil {
			t.Fatal(postErr)
		}
		if ex := victim.Exits(); len(ex) != 1 || ex[0].Signal != int(syscall.SIGKILL) {
			t.Fatalf("victim exit %+v, want one exit by SIGKILL", ex)
		}
		if why := victim.Check(true); why != "" {
			t.Fatal(why)
		}
		verifyComplete(t, bystander, sb, h, "bystander", lineCount*2)
		NoStrayGroups(t, []int{pgid})
	})
}

// kill -9 of the desktop client process, over and over, while a session streams. The client
// persists each seq after applying it, so each kill can repeat at most the one record in flight;
// no seq is ever skipped, and the exit arrives.
func TestChaosKillClient(t *testing.T) {
	Leaks(t)
	Some(t, 4, func(t *testing.T, r *rand.Rand) {
		state := t.TempDir()
		srv := InProcess(t, state, nil)
		c := NewClient(t, Unix(state), &MemStore{}, nil)
		if _, err := c.Start(t.Context(), PipeSpec("s1", lineScript(400))); err != nil {
			t.Fatal(err)
		}
		c.Close() // the agent keeps running
		dir := t.TempDir()
		env := HelperClientEnv{State: state, Store: filepath.Join(dir, "store.json"), Applied: filepath.Join(dir, "applied"), Session: "s1"}
		kills := 3
		for range kills {
			cmd := exec.Command(os.Args[0], env.Args()...)
			if err := cmd.Start(); err != nil {
				t.Fatal(err)
			}
			time.Sleep(time.Duration(40+r.IntN(80)) * time.Millisecond)
			_ = cmd.Process.Kill()
			_ = cmd.Wait()
		}
		out, err := exec.Command(os.Args[0], env.Args()...).CombinedOutput()
		if err != nil {
			t.Fatalf("final helper client: %v\n%s", err, out)
		}
		seqs := readSeqs(t, env.Applied)
		sess, _ := srv.Manager().Session("s1")
		if why := seqRun(seqs, sess.Info().LastSeq, kills); why != "" {
			t.Fatal(why)
		}
	})
}

func readSeqs(t *testing.T, path string) []uint64 {
	t.Helper()
	f, err := os.Open(path)
	if err != nil {
		t.Fatal(err)
	}
	defer f.Close()
	var out []uint64
	sc := bufio.NewScanner(f)
	for sc.Scan() {
		n, err := strconv.ParseUint(sc.Text(), 10, 64)
		if err != nil { // a kill can cut the last line short
			continue
		}
		out = append(out, n)
	}
	return out
}

// seqRun returns why seqs is not 1..last with at most maxRepeats repeats of a seq right after
// itself, or "".
func seqRun(seqs []uint64, last uint64, maxRepeats int) string {
	repeats, next := 0, uint64(1)
	for _, s := range seqs {
		switch {
		case s == next:
			next++
		case s < next && s == next-1:
			repeats++
		default:
			return fmt.Sprintf("applied seq %d where %d was due", s, next)
		}
	}
	if next-1 != last {
		return fmt.Sprintf("applied through seq %d, journal has %d", next-1, last)
	}
	if repeats > maxRepeats {
		return fmt.Sprintf("%d repeated seqs after %d kills", repeats, maxRepeats)
	}
	return ""
}
