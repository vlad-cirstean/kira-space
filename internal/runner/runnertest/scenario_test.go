package runnertest

import (
	"context"
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/journal"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

const lineCount = 30

// lineScript prints line0..line<n-1>, a few ms apart, then exits 0.
func lineScript(n int) string {
	return fmt.Sprintf(`i=0; while [ $i -lt %d ]; do echo line$i; i=$((i+1)); sleep 0.002; done`, n)
}

func wantLines(n int) []string {
	out := make([]string, n)
	for i := range out {
		out[i] = fmt.Sprintf("line%d", i)
	}
	return out
}

// holdOpen makes script wait after its work until release runs. A session that must outlive its
// hook posts needs it: a hook posted after the child ended is a legitimate 410, which a loaded
// machine would otherwise hit by chance.
func holdOpen(t testing.TB, script string) (string, func()) {
	t.Helper()
	hold := filepath.Join(t.TempDir(), "release")
	return script + fmt.Sprintf("; while [ ! -e %q ]; do sleep 0.01; done", hold), func() {
		if err := os.WriteFile(hold, nil, 0o600); err != nil {
			t.Error(err)
		}
	}
}

// postHooks posts n hooks for session, a few ms apart. Strict ends at the first refusal; lenient
// carries on, since an injected disk fault may fail a hook that was never acknowledged.
func postHooks(h *Hooks, session string, n int, strict bool) chan error {
	done := make(chan error, 1)
	go func() {
		for i := range n {
			if err := h.Post(session, HookBody(session, i)); err != nil && strict {
				done <- err
				return
			}
			time.Sleep(4 * time.Millisecond)
		}
		done <- nil
	}()
	return done
}

// driveOpts shape drive.
type driveOpts struct {
	hooks      int
	lenient    bool   // hook refusals are tolerated
	afterStart func() // runs once the session exists, before it is attached
}

// drive starts session id through c, attaches a Ledger, posts nHooks hooks into the running
// session and waits for it to end. The returned Session is done.
func drive(t testing.TB, c *client.Client, srv *daemon.Server, id string, o driveOpts) (*Ledger, *client.Session, *Hooks) {
	t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), 60*time.Second)
	defer cancel()
	script, release := lineScript(lineCount), func() {}
	if o.hooks > 0 {
		script, release = holdOpen(t, script)
	}
	if _, err := c.Start(ctx, PipeSpec(id, script)); err != nil {
		t.Fatalf("start: %v", err)
	}
	if o.afterStart != nil {
		o.afterStart()
	}
	led := &Ledger{}
	s, err := c.Open(id, led)
	if err != nil {
		t.Fatal(err)
	}
	h := NewHooks(srv.HooksSockPath(), srv.HookToken())
	t.Cleanup(h.Close)
	posted := postHooks(h, id, o.hooks, !o.lenient)
	postErr := <-posted
	release()
	select {
	case <-s.Done():
	case <-ctx.Done():
		t.Fatalf("session never ended: applied %d records, last seq %d", led.Count(), s.Last())
	}
	if postErr != nil {
		t.Fatalf("hook post: %v", postErr)
	}
	return led, s, h
}

// verifyComplete asserts the delivery contract of a pipe session that ran lineScript with hooks:
// every seq once and dense, every line in order, every acknowledged hook once and in order, one
// exit.
func verifyComplete(t testing.TB, led *Ledger, s *client.Session, h *Hooks, id string, n int) {
	t.Helper()
	if s.Err() != nil {
		t.Fatalf("session error: %v", s.Err())
	}
	if why := led.Check(true); why != "" {
		t.Fatal(why)
	}
	if got, want := led.Texts(journal.KindLine), wantLines(n); fmt.Sprint(got) != fmt.Sprint(want) {
		t.Fatalf("lines %v, want %v", got, want)
	}
	if why := led.HooksDelivered(h.Acked(id)); why != "" {
		t.Fatal(why)
	}
	if ex := led.Exits(); len(ex) != 1 || ex[0].Code != 0 || ex[0].Lost {
		t.Fatalf("exit records %+v, want one clean exit", ex)
	}
}

func asReject(err error, target **proto.RejectError) bool { return errors.As(err, target) }
