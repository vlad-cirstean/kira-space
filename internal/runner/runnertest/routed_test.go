package runnertest

import (
	"context"
	"fmt"
	"slices"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/pack"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// desk is a scripted desktop: it records each routed op it gets and answers it, or hangs up on
// the first Drop ops the way a lost link does.
type desk struct {
	mu   sync.Mutex
	seen []proto.RoutedOp
	Drop int
}

func (d *desk) handle(_ context.Context, first proto.Message, st pack.HalfCloser) {
	op, ok := first.(*proto.RoutedOp)
	if !ok {
		return
	}
	d.mu.Lock()
	d.seen = append(d.seen, *op)
	drop := d.Drop > 0
	if drop {
		d.Drop--
	}
	d.mu.Unlock()
	if drop {
		return
	}
	_ = proto.WriteFrame(st, &proto.OpStep{Line: "step " + op.Op + " " + op.Branch})
	code := 0
	if op.Branch == "bad" {
		code = 1
	}
	_ = proto.WriteFrame(st, &proto.OpDone{ID: op.ID, Code: code})
}

func (d *desk) ids() []uint {
	d.mu.Lock()
	defer d.mu.Unlock()
	var out []uint
	for _, o := range d.seen {
		out = append(out, o.ID)
	}
	return out
}

func (d *desk) first() proto.RoutedOp {
	d.mu.Lock()
	defer d.mu.Unlock()
	return d.seen[0]
}

func routed(branch string) proto.RoutedOp {
	return proto.RoutedOp{
		Op: proto.OpPush, Repo: "r1", Dir: "/kira/work/wt/r1/" + branch, GitDir: "/kira/work/repos/r1.git",
		Branch: branch, Runner: "/opt/kira/bin/kira-runner",
	}
}

// helper dials the daemon like a kira-git process does.
func helper(t *testing.T, state string) *client.Conn {
	t.Helper()
	conn, err := client.Dial(context.Background(), Unix(state), client.Options{KiraVersion: "kira-git"})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = conn.Close() })
	return conn
}

func serveDesk(t *testing.T, state string, d *desk) *client.Client {
	t.Helper()
	return NewClient(t, Unix(state), &MemStore{}, func(c *client.Config) { c.Options.OnPeerStream = d.handle })
}

func TestRoutedOpLive(t *testing.T) {
	Leaks(t)
	state := t.TempDir()
	InProcess(t, state, nil)
	d := &desk{}
	serveDesk(t, state, d)
	WaitFor(t, 10*time.Second, "the desktop to register", func() bool {
		_, err := helper(t, state).RoutedOp(context.Background(), routed("probe"), func(string) {})
		return err == nil && len(d.ids()) > 0
	})
	var lines []string
	done, err := helper(t, state).RoutedOp(context.Background(), routed("bad"), func(l string) { lines = append(lines, l) })
	if err != nil || done.Queued || done.Code != 1 || !slices.Equal(lines, []string{"step push bad"}) {
		t.Fatalf("done %+v lines %v err %v", done, lines, err)
	}
	ops, err := helper(t, state).OpStatus(context.Background())
	last := ops[len(ops)-1]
	if err != nil || last.State != proto.OpFailed || last.Code != 1 || !slices.Equal(last.Lines, lines) {
		t.Fatalf("status %+v err %v", ops, err)
	}
}

func TestRoutedOpQueueSurvivesRestartAndRunsInOrder(t *testing.T) {
	Leaks(t)
	state := t.TempDir()
	srv := InProcess(t, state, nil)
	for i := range 3 {
		done, err := helper(t, state).RoutedOp(context.Background(), routed(fmt.Sprintf("b%d", i)), func(string) {})
		if err != nil || !done.Queued || done.ID != uint(i+1) {
			t.Fatalf("op %d: %+v %v", i, done, err)
		}
	}
	// The daemon exits while the desktop is away; the queue is on disk.
	if err := srv.Close(); err != nil {
		t.Fatal(err)
	}
	InProcess(t, state, nil)
	d := &desk{}
	serveDesk(t, state, d)
	WaitFor(t, 20*time.Second, "the queued ops to reach the desktop", func() bool { return len(d.ids()) == 3 })
	if got := d.ids(); !slices.Equal(got, []uint{1, 2, 3}) {
		t.Fatalf("order %v", got)
	}
	if first := d.first(); !first.Replayed || first.QueuedMs == 0 {
		t.Fatalf("a queued op arrives marked replayed: %+v", first)
	}
	WaitFor(t, 10*time.Second, "every op to finish", func() bool {
		ops, err := helper(t, state).OpStatus(context.Background())
		return err == nil && len(ops) == 3 && ops[2].State == proto.OpOK
	})
}

func TestRoutedOpRequeuedWhenTheLinkBreaks(t *testing.T) {
	Leaks(t)
	state := t.TempDir()
	InProcess(t, state, nil)
	d := &desk{Drop: 1}
	serveDesk(t, state, d)
	WaitFor(t, 10*time.Second, "the desktop to register", func() bool {
		done, err := helper(t, state).RoutedOp(context.Background(), routed("x"), func(string) {})
		return err == nil && (done.Queued || done.Code == 0)
	})
	// The first op was hung up on: it is queued again and runs when the next op or link wakes the
	// worker. A later op pushes both through, oldest first.
	done, err := helper(t, state).RoutedOp(context.Background(), routed("y"), func(string) {})
	if err != nil || done.Queued || done.Code != 0 {
		t.Fatalf("second op: %+v %v", done, err)
	}
	ops, _ := helper(t, state).OpStatus(context.Background())
	for _, o := range ops {
		if o.State != proto.OpOK {
			t.Fatalf("every op ends done once the desktop answers: %+v", ops)
		}
	}
}

func TestRoutedOpRefusals(t *testing.T) {
	Leaks(t)
	state := t.TempDir()
	InProcess(t, state, nil)
	for name, mut := range map[string]func(*proto.RoutedOp){
		"unknown op":     func(o *proto.RoutedOp) { o.Op = "force-push" },
		"dotted repo":    func(o *proto.RoutedOp) { o.Repo = "../x" },
		"relative dir":   func(o *proto.RoutedOp) { o.Dir = "wt/x" },
		"space runner":   func(o *proto.RoutedOp) { o.Runner = "/opt/my runner" },
		"flag branch":    func(o *proto.RoutedOp) { o.Branch = "-f" },
		"push no branch": func(o *proto.RoutedOp) { o.Branch = "" },
	} {
		op := routed("b")
		mut(&op)
		if _, err := helper(t, state).RoutedOp(context.Background(), op, func(string) {}); err == nil {
			t.Errorf("%s: refused expected", name)
		}
	}
	if ops, _ := helper(t, state).OpStatus(context.Background()); len(ops) != 0 {
		t.Fatalf("a refused op is never queued: %+v", ops)
	}
}

// A desktop that never answers fails the op at the timeout instead of queueing it again, and the
// next op runs.
func TestRoutedOpTimeoutFailsAndUnblocksQueue(t *testing.T) {
	Leaks(t)
	state := t.TempDir()
	InProcess(t, state, func(c *daemon.ServerConfig) { c.OpTimeout = 300 * time.Millisecond })
	hang := make(chan struct{})
	t.Cleanup(func() { close(hang) })
	var mu sync.Mutex
	n := 0
	NewClient(t, Unix(state), &MemStore{}, func(c *client.Config) {
		c.Options.OnPeerStream = func(_ context.Context, first proto.Message, st pack.HalfCloser) {
			op, ok := first.(*proto.RoutedOp)
			if !ok {
				return
			}
			mu.Lock()
			n++
			stuck := n == 1
			mu.Unlock()
			if stuck {
				<-hang
				return
			}
			_ = proto.WriteFrame(st, &proto.OpDone{ID: op.ID})
		}
	})
	for _, b := range []string{"a", "b"} {
		if _, err := helper(t, state).RoutedOp(context.Background(), routed(b), func(string) {}); err != nil {
			t.Fatal(err)
		}
	}
	WaitFor(t, 10*time.Second, "the first op to fail and the second to run", func() bool {
		ops, err := helper(t, state).OpStatus(context.Background())
		return err == nil && len(ops) == 2 && ops[0].State == proto.OpFailed && ops[1].State == proto.OpOK
	})
	mu.Lock()
	defer mu.Unlock()
	if n < 2 {
		t.Fatalf("desktop saw %d ops", n)
	}
}
