package runnertest

import (
	"context"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"regexp"
	"strconv"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/journal"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// SoakEnv sets how long TestRunnerSoak runs, as a Go duration (the plan's runs: 10m, 4h).
// Without it the test runs a short version, so the code stays exercised in every run.
const SoakEnv = "KIRA_RUNNER_SOAK"

const (
	soakSlots   = 8
	soakRetain  = 256 << 10
	soakSegment = 64 << 10
)

// soakSession is one generation of a slot: the ledger survives client restarts.
type soakSession struct {
	id     string
	pty    bool
	lines  int
	ledger *Ledger
	acked  []string
	sess   *client.Session
}

// fleet is the desktop side of the soak: one Client at a time, replaced on a schedule, with every
// unfinished session reattached from the shared seq store.
type fleet struct {
	t     *testing.T
	tr    *Transport
	store *MemStore

	mu       sync.Mutex
	cur      *client.Client
	active   map[string]*soakSession
	restarts int
}

func (f *fleet) newClient() *client.Client {
	return client.New(client.Config{
		Transport: f.tr, Store: f.store, Options: client.Options{KiraVersion: "soak"}, OfflineAfter: 3,
		Backoff: ConstantGap(10 * time.Millisecond),
	})
}

// onClient runs fn on the current client. A planned restart can close the client a slot just
// fetched; the requests slots send are idempotent on the session id, so that one case repeats on
// the replacement. A client closed with no replacement (the test is over) still fails.
func (f *fleet) onClient(fn func(*client.Client) error) error {
	for {
		c := f.client()
		err := fn(c)
		if errors.Is(err, client.ErrClosed) && f.client() != c {
			continue
		}
		return err
	}
}

func (f *fleet) client() *client.Client {
	f.mu.Lock()
	defer f.mu.Unlock()
	return f.cur
}

// restart is the desktop quitting and starting again: agents keep running in the daemon.
func (f *fleet) restart() {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.cur.Close()
	f.cur = f.newClient()
	f.restarts++
	for _, s := range f.active {
		sess, err := f.cur.Open(s.id, s.ledger)
		if err != nil {
			f.t.Errorf("reopen %s: %v", s.id, err)
			continue
		}
		s.sess = sess
	}
}

func (f *fleet) open(s *soakSession) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	sess, err := f.cur.Open(s.id, s.ledger)
	if err != nil {
		return err
	}
	s.sess = sess
	f.active[s.id] = s
	return nil
}

func (f *fleet) drop(id string) {
	f.mu.Lock()
	delete(f.active, id)
	f.mu.Unlock()
}

// soakScript prints lines "T<k> xxx..." for k in 0..n-1 (padded, so a PTY session outruns its
// retention), a few ms apart.
func soakScript(n int, pad bool) string {
	fill := ""
	if pad {
		fill = " $(printf 'x%.0s' $(seq 1 400))"
	}
	return fmt.Sprintf(`i=0; f="%s"; while [ $i -lt %d ]; do echo "T$i$f"; i=$((i+1)); sleep 0.004; done`, fill, n)
}

var tokenRe = regexp.MustCompile(`T(\d+)`)

// verifySoak checks one finished soak session against the delivery contract.
func verifySoak(s *soakSession) string {
	if why := s.ledger.Check(true); why != "" {
		return why
	}
	ex := s.ledger.Exits()
	if len(ex) != 1 {
		return fmt.Sprintf("%d exit records", len(ex))
	}
	var texts []string
	if s.pty {
		texts = []string{s.ledger.Output()}
	} else {
		texts = s.ledger.Texts(journal.KindLine)
	}
	// Tokens count up by one. A retention gap may only cut the front, a lost exit only the end.
	var seen []int
	for _, txt := range texts {
		for _, m := range tokenRe.FindAllStringSubmatch(txt, -1) {
			n, _ := strconv.Atoi(m[1])
			seen = append(seen, n)
		}
	}
	gapped := len(s.ledger.Gaps()) > 0
	for i := 1; i < len(seen); i++ {
		if seen[i] != seen[i-1]+1 {
			return fmt.Sprintf("tokens jump from %d to %d", seen[i-1], seen[i])
		}
	}
	if !ex[0].Lost && ex[0].Code == 0 && len(seen) > 0 && seen[len(seen)-1] != s.lines-1 {
		return fmt.Sprintf("clean exit but last token %d, want %d", seen[len(seen)-1], s.lines-1)
	}
	if len(seen) > 0 && seen[0] != 0 && !gapped {
		return fmt.Sprintf("first token %d without a gap record", seen[0])
	}
	if i := subsequenceMiss(s.acked, s.ledger.Texts(journal.KindHook)); i >= 0 {
		return fmt.Sprintf("hook %d answered 200 but never applied", i)
	}
	return ""
}

// TestRunnerSoak runs eight mixed PTY and pipe sessions against a real daemon process while the
// link takes seeded faults, the desktop client restarts and the daemon is killed -9 now and then.
// KIRA_RUNNER_SOAK=<duration> sets the length (10m for the Part run, 4h for the owner). It asserts
// the delivery contract on every session, the journal disk bound, and no leaked goroutine,
// descriptor or process.
func TestRunnerSoak(t *testing.T) {
	Leaks(t)
	dur := 4 * time.Second
	if v := os.Getenv(SoakEnv); v != "" {
		d, err := time.ParseDuration(v)
		if err != nil {
			t.Fatalf("%s=%q: %v", SoakEnv, v, err)
		}
		dur = d
	}
	seed := Seeds(t)[0]
	t.Logf("soak %s seed=%d replay: %s=%d %s=%s go test ./internal/runner/... -run '^TestRunnerSoak$'", dur, seed, SeedEnv, seed, SoakEnv, dur)
	r := NewRand(seed)
	t.Setenv(daemon.DebugEnv, "1")
	t.Setenv(EnvRetain, strconv.Itoa(soakRetain))
	t.Setenv(EnvSegment, strconv.Itoa(soakSegment))
	p := StartProc(t)
	var rmu sync.Mutex // r is not safe for concurrent use
	draw := func(n int) int { rmu.Lock(); defer rmu.Unlock(); return r.IntN(n) }

	faulty := &Transport{Inner: p.Transport(), Seed: r.Uint64(), Plans: func(int) Plan {
		if draw(2) == 0 {
			return Plan{}
		}
		kind := []Kind{KindCut, KindTruncate, KindHalfClose, KindPartition}[draw(4)]
		rmu.Lock()
		pl := RandomPlan(r, kind)
		rmu.Unlock()
		pl.After = pl.After/2 + 200 // let a handshake and some records through, so every link makes progress
		pl.Hold /= 2
		return pl
	}}
	f := &fleet{t: t, tr: faulty, store: &MemStore{}, active: map[string]*soakSession{}}
	f.cur = f.newClient()
	ctx, cancel := context.WithTimeout(t.Context(), dur+5*time.Minute)
	defer cancel()
	if _, err := f.cur.Wait(ctx); err != nil {
		t.Fatal(err)
	}
	base := Stats(t, p.Transport())

	var hmu sync.Mutex
	var hooks *Hooks
	post := func(s *soakSession, i int) {
		hmu.Lock()
		h := hooks
		hmu.Unlock()
		body := HookBody(s.id, i)
		if h == nil || h.Post(s.id, body) != nil {
			env, err := f.client().HookEnv(ctx, s.id)
			if err != nil {
				return
			}
			nh := NewHooks(env.Socket, func(session string) string {
				e, err := f.client().HookEnv(ctx, session)
				if err != nil {
					return ""
				}
				return e.Token
			})
			hmu.Lock()
			if hooks != nil {
				hooks.Close()
			}
			hooks, h = nh, nh
			hmu.Unlock()
			if h.Post(s.id, body) != nil {
				return
			}
		}
		s.acked = append(s.acked, body)
	}

	deadline := time.Now().Add(dur)
	var finished []*soakSession
	var fmu sync.Mutex
	var wg sync.WaitGroup
	for slot := range soakSlots {
		wg.Add(1)
		go func() {
			defer wg.Done()
			for gen := 0; time.Now().Before(deadline); gen++ {
				s := &soakSession{id: fmt.Sprintf("slot%d-g%d", slot, gen), pty: slot%2 == 0, lines: 100 + draw(400), ledger: &Ledger{}}
				spec := proto.SpawnSpec{Session: s.id, Mode: proto.ModePipe, Argv: []string{"sh", "-c", soakScript(s.lines, false)}}
				if s.pty {
					spec.Mode, spec.Cols, spec.Rows = proto.ModePTY, 200, 50
					spec.Argv = []string{"sh", "-c", soakScript(s.lines, true)}
				}
				if err := f.onClient(func(c *client.Client) (err error) { _, err = c.Start(ctx, spec); return }); err != nil {
					t.Errorf("start %s: %v", s.id, err)
					return
				}
				if err := f.open(s); err != nil {
					t.Errorf("open %s: %v", s.id, err)
					return
				}
				for i := 0; len(s.ledger.Exits()) == 0; i++ {
					if ctx.Err() != nil {
						t.Errorf("%s never exited: applied %d records", s.id, s.ledger.Count())
						return
					}
					if i%5 == 0 {
						post(s, i/5)
					}
					time.Sleep(5 * time.Millisecond)
				}
				f.drop(s.id)
				fmu.Lock()
				finished = append(finished, s)
				fmu.Unlock()
				_ = f.onClient(func(c *client.Client) error { return c.Forget(ctx, s.id) })
			}
		}()
	}

	// Desktop restarts, daemon kills and the disk bound check, on their own schedule.
	restartEvery := func() time.Duration {
		if dur >= 5*time.Minute {
			return time.Duration(30+draw(60)) * time.Second
		}
		return dur/6 + time.Duration(draw(int(dur/6)+1))
	}
	killEvery := max(dur/3, 2*time.Second)
	nextRestart, nextKill, nextCheck := time.Now().Add(restartEvery()), time.Now().Add(killEvery), time.Now()
	kills := 0
	for time.Now().Before(deadline) {
		time.Sleep(20 * time.Millisecond)
		now := time.Now()
		switch {
		case now.After(nextRestart):
			f.restart()
			nextRestart = now.Add(restartEvery())
		case now.After(nextKill):
			if _, err := p.Pid(); err == nil {
				p.Kill(t)
				kills++
			}
			nextKill = now.Add(killEvery)
		case now.After(nextCheck):
			// every live or unforgotten session holds retention plus two segments plus its events
			if size, bound := dirSize(filepath.Join(p.State, "journal")), int64(soakSlots*3)*(soakRetain+3*soakSegment)+8<<20; size > bound {
				t.Errorf("journal is %d KiB, bound %d KiB", size>>10, bound>>10)
			}
			nextCheck = now.Add(time.Second)
		}
	}
	wg.Wait()
	if t.Failed() {
		return
	}

	fmu.Lock()
	defer fmu.Unlock()
	lost := 0
	for _, s := range finished {
		if why := verifySoak(s); why != "" {
			t.Errorf("%s (%d lines, pty=%t): %s", s.id, s.lines, s.pty, why)
		}
		if ex := s.ledger.Exits(); len(ex) == 1 && ex[0].Lost {
			lost++
		}
	}
	t.Logf("%d sessions, %d lost to %d daemon kills, %d client restarts, %d links dialed, %d faults fired", len(finished), lost, kills, f.restarts, faulty.Dials(), faulty.Fired())
	if len(finished) == 0 {
		t.Fatal("no session finished")
	}
	f.client().Close()
	hmu.Lock()
	if hooks != nil {
		hooks.Close()
	}
	hmu.Unlock()

	// Everything forgotten: the daemon is back to its idle resource counts.
	var now *proto.DebugInfo
	WaitFor(t, time.Minute, "daemon resources to return to baseline", func() bool {
		now = Stats(t, p.Transport())
		return now.FDs <= base.FDs+2 && now.Goroutines <= base.Goroutines+3 && now.Live == 0
	})
	t.Logf("daemon fds %d -> %d, goroutines %d -> %d, sessions left %d", base.FDs, now.FDs, base.Goroutines, now.Goroutines, now.Sessions)
	for _, g := range p.Pgids() {
		NoStrayGroups(t, []int{g})
	}
}
