package runnertest

import (
	"bytes"
	"context"
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// stopSpecs are three running sessions: a PTY agent, a pipe run that ignores the hangup (so the
// stop must kill it after the grace) and an untagged orphan.
func stopSpecs() []proto.SpawnSpec {
	return []proto.SpawnSpec{
		{Session: "agent1", Mode: proto.ModePTY, Argv: []string{"cat"}, Cols: 80, Rows: 24, Tag: proto.Tag{Kind: proto.TagAgent, Owner: "t1", Title: "claude"}},
		func() proto.SpawnSpec {
			s := PipeSpec("run1", `trap "" HUP; sleep 600`)
			s.Tag = proto.Tag{Kind: proto.TagRun, Owner: "r1"}
			return s
		}(),
		PipeSpec("orphan1", "sleep 600"),
	}
}

func dialProc(t *testing.T, p *Proc) *client.Conn {
	t.Helper()
	ctx, cancel := context.WithTimeout(t.Context(), 20*time.Second)
	defer cancel()
	conn, err := client.Dial(ctx, p.Transport(), client.Options{KiraVersion: "chaos"})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = conn.Close() })
	return conn
}

func startAll(t *testing.T, conn *client.Conn) {
	t.Helper()
	for _, sp := range stopSpecs() {
		if _, err := conn.Start(t.Context(), sp); err != nil {
			t.Fatal(err)
		}
	}
}

func running(t *testing.T, conn *client.Conn) []proto.SessionInfo {
	t.Helper()
	all, err := conn.List(t.Context())
	if err != nil {
		t.Fatal(err)
	}
	return slices.DeleteFunc(all, func(i proto.SessionInfo) bool { return !i.Running })
}

// StopAll hangs up what listens, kills what ignores the hangup after the grace, leaves no stray
// process group, and Exit closes the daemon after the answer. List carries tag, pid and start
// time, and a tag survives a daemon restart.
func TestStopAll(t *testing.T) {
	Leaks(t)

	t.Run("tags", func(t *testing.T) {
		p := StartProc(t)
		conn := dialProc(t, p)
		startAll(t, conn)
		byID := map[string]proto.SessionInfo{}
		for _, i := range running(t, conn) {
			byID[i.Session] = i
		}
		if got := byID["agent1"].Tag; got != (proto.Tag{Kind: proto.TagAgent, Owner: "t1", Title: "claude"}) {
			t.Fatalf("agent tag %+v", got)
		}
		if byID["run1"].Tag.Kind != proto.TagRun || byID["orphan1"].Tag != (proto.Tag{}) {
			t.Fatalf("tags %+v %+v", byID["run1"].Tag, byID["orphan1"].Tag)
		}
		for id, i := range byID {
			if i.Pid <= 0 || i.StartMs <= 0 {
				t.Fatalf("%s: pid %d start %d", id, i.Pid, i.StartMs)
			}
		}
		pgids := p.Pgids()
		p.Kill(t)
		conn2 := dialProc(t, p) // starts a daemon that reloads the journals
		all, err := conn2.List(t.Context())
		if err != nil || len(all) != 3 {
			t.Fatalf("list after restart: %v, %v", all, err)
		}
		for _, i := range all {
			if i.Running {
				t.Fatalf("%s still running after the daemon restart", i.Session)
			}
			if want := byID[i.Session].Tag; i.Tag != want {
				t.Fatalf("%s tag after restart %+v, want %+v", i.Session, i.Tag, want)
			}
		}
		NoStrayGroups(t, pgids)
	})

	t.Run("stop", func(t *testing.T) {
		p := StartProc(t)
		conn := dialProc(t, p)
		startAll(t, conn)
		pgids := p.Pgids()
		if len(pgids) != 3 {
			t.Fatalf("groups %v, want 3", pgids)
		}
		ids, err := conn.StopAll(t.Context(), 300*time.Millisecond, false)
		if err != nil {
			t.Fatal(err)
		}
		if !slices.Equal(ids, []string{"agent1", "orphan1", "run1"}) {
			t.Fatalf("stopped %v", ids)
		}
		if n := len(running(t, conn)); n != 0 {
			t.Fatalf("%d sessions still running", n)
		}
		NoStrayGroups(t, pgids)
		again, err := conn.StopAll(t.Context(), 300*time.Millisecond, false)
		if err != nil || len(again) != 0 {
			t.Fatalf("second stop: %v, %v", again, err)
		}
	})

	t.Run("exit", func(t *testing.T) {
		p := StartProc(t)
		conn := dialProc(t, p)
		startAll(t, conn)
		pgids := p.Pgids()
		if _, err := conn.StopAll(t.Context(), 300*time.Millisecond, true); err != nil {
			t.Fatal(err)
		}
		WaitFor(t, 15*time.Second, "daemon to exit", func() bool { return daemon.LockFree(p.State) })
		if _, err := os.Stat(filepath.Join(p.State, daemon.StateFile)); !os.IsNotExist(err) {
			t.Fatalf("state.json after exit: %v", err)
		}
		NoStrayGroups(t, pgids)
	})

	t.Run("cli", func(t *testing.T) {
		p := StartProc(t)
		conn := dialProc(t, p)
		startAll(t, conn)
		pgids := p.Pgids()
		home := p.Launcher.Home
		if err := os.MkdirAll(filepath.Join(home, "stale"), 0o700); err != nil { // a version dir with no daemon
			t.Fatal(err)
		}
		self, err := os.Executable()
		if err != nil {
			t.Fatal(err)
		}
		cli := func(args ...string) (string, error) {
			var out bytes.Buffer
			cmd := exec.Command(self, args...)
			cmd.Stdout = &out
			err := cmd.Run()
			return out.String(), err
		}
		list, err := cli("list", "--home", home)
		if err != nil {
			t.Fatal(err)
		}
		if lines := strings.Split(strings.TrimSpace(list), "\n"); len(lines) != 3 ||
			!strings.HasPrefix(lines[0], "chaos agent1 agent t1 pid ") ||
			!strings.HasPrefix(lines[2], "chaos run1 run r1 pid ") ||
			!strings.HasPrefix(lines[1], "chaos orphan1 other - pid ") {
			t.Fatalf("list output:\n%s", list)
		}
		out, err := cli("stop", "--home", home, "--grace", "300ms")
		if err != nil {
			t.Fatal(err)
		}
		if strings.TrimSpace(out) != "chaos: stopped 3" {
			t.Fatalf("stop output %q", out)
		}
		WaitFor(t, 15*time.Second, "daemon to exit", func() bool { return daemon.LockFree(p.State) })
		NoStrayGroups(t, pgids)
	})
}
