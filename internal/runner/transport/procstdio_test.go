package transport_test

import (
	"bytes"
	"context"
	"fmt"
	"io"
	"math/rand/v2"
	"os"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/journal"
	"github.com/kirathecat/kira-studio/internal/runner/runnertest"
	"github.com/kirathecat/kira-studio/internal/runner/transport"
)

// TestMain lets the test binary stand in for `kira-runner --stdio --state <dir>`, the command a
// Docker host runs through `docker exec -i`; every other argument goes to the shared harness.
func TestMain(m *testing.M) {
	if code, ok := runnertest.StdioMain(os.Args); ok {
		os.Exit(code)
	}
	runnertest.Main(m)
}

// The link is the process's stdin and stdout, stderr is kept up to 64 KiB without ever blocking
// the process, and Close ends it.
func TestProcStdioLink(t *testing.T) {
	runnertest.Leaks(t)
	var stderr bytes.Buffer
	p := transport.ProcStdio{
		Argv:   []string{"sh", "-c", "head -c 200000 /dev/zero >&2; cat"},
		Env:    []string{"KIRA_TEST=1"},
		Tag:    "docker:h1",
		Stderr: &stderr,
	}
	if p.Name() != "docker:h1" {
		t.Fatalf("Name = %q", p.Name())
	}
	l, err := p.Dial(t.Context())
	if err != nil {
		t.Fatal(err)
	}
	if _, err := io.WriteString(l, "ping"); err != nil {
		t.Fatal(err)
	}
	got := make([]byte, 4)
	if _, err := io.ReadFull(l, got); err != nil || string(got) != "ping" {
		t.Fatalf("echo = %q, %v", got, err)
	}
	_ = l.Close()
	if stderr.Len() != transport.StderrCap {
		t.Fatalf("stderr kept %d bytes, want the %d cap", stderr.Len(), transport.StderrCap)
	}
	if _, err := (transport.ProcStdio{Argv: []string{"/no/such/kira-runner"}}).Dial(t.Context()); err == nil {
		t.Fatal("a missing command dialed")
	}
}

// Over a `--stdio` process link, with cuts, truncations, half-closes and partitions on the first
// links, the desktop still sees every record once and in order, and one exit. The agent lives in
// the daemon, so each new `--stdio` process reattaches it.
func TestProcStdioLinkFaults(t *testing.T) {
	runnertest.Leaks(t)
	runnertest.Some(t, 4, func(t *testing.T, r *rand.Rand) {
		proc := runnertest.StartProc(t)
		self, err := os.Executable()
		if err != nil {
			t.Fatal(err)
		}
		inner := transport.ProcStdio{Argv: []string{self, "--stdio", "--state", proc.State}, Tag: "docker:test"}
		ft := runnertest.Faulty(inner, r, 3, 0, runnertest.KindCut, runnertest.KindTruncate, runnertest.KindHalfClose, runnertest.KindPartition)
		c := runnertest.NewClient(t, ft, &runnertest.MemStore{}, nil)
		ctx, cancel := context.WithTimeout(context.Background(), 60*time.Second)
		defer cancel()
		const lines = 30
		script := fmt.Sprintf("i=0; while [ $i -lt %d ]; do i=$((i+1)); echo line$i; sleep 0.02; done", lines)
		if _, err := c.Start(ctx, runnertest.PipeSpec("s1", script)); err != nil {
			t.Fatal(err)
		}
		led := &runnertest.Ledger{}
		s, err := c.Open("s1", led)
		if err != nil {
			t.Fatal(err)
		}
		select {
		case <-s.Done():
		case <-ctx.Done():
			t.Fatalf("session never ended: %d records, last seq %d", led.Count(), s.Last())
		}
		if s.Err() != nil {
			t.Fatal(s.Err())
		}
		if why := led.Check(true); why != "" {
			t.Fatal(why)
		}
		if got := led.Texts(journal.KindLine); len(got) != lines || got[0] != "line1" || got[lines-1] != fmt.Sprintf("line%d", lines) {
			t.Fatalf("lines %d (%v)", len(got), got)
		}
		if ex := led.Exits(); len(ex) != 1 || ex[0].Code != 0 {
			t.Fatalf("exits %+v", ex)
		}
		t.Logf("dials=%d fired=%d", ft.Dials(), ft.Fired())
	})
}
