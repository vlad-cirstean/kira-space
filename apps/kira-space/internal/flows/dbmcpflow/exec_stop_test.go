package dbmcpflow

import (
	"context"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"syscall"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const execStopKey = "dbmcp-exec-stop"

// TestExecStop: an exec run shows as a running row, Stop ends its process group, and the agent gets
// the output so far.
func TestExecStop(t *testing.T) {
	k := newExecFixture(t)
	k.captureLog(t)
	dir := t.TempDir()
	pids := func(name string) string { return filepath.Join(dir, name+".pids") }
	k.app.Scenario(fakeagent.Scenario{Kubectl: []fakeagent.KubectlRule{
		{Match: "logs -f stop-pod", Stdout: "starting\n", Follow: true, SpawnChild: true, PidFile: pids("stop")},
		{Match: "logs -f term-pod", Follow: true, SpawnChild: true, IgnoreTerm: true, PidFile: pids("term")},
		{Match: "logs -f cap-pod", Stdout: "capped\n", Follow: true},
	}})
	srv, sess, envID := k.execSetup(t, "127.0.0.1", false)
	k.allowCurl(t)

	follow := func(pod string) chan callOutcome {
		ch := callToolAsync(sess, "exec", execCall("kubectl logs -f "+pod+" -n default --context kind-dev", "read", true))
		k.answerItems(t, true, k.pending(t).Item.ID)
		return ch
	}

	t.Run("stop", func(t *testing.T) {
		ch := follow("stop-pod")
		running := k.execRow(t, "kubectl", oplog.StatusRunning)
		if running.Category != "exec" || running.Module != "exec" || !running.Cancellable || running.Command == nil || !strings.HasPrefix(*running.Command, "kubectl logs -f stop-pod") {
			t.Fatalf("running row = %+v, want a cancellable exec row with the command", running)
		}
		pid, child := readPids(t, pids("stop"))
		k.app.Contract(t, execStopKey, "OpsService.Recent#running", []oplog.Record{k.rowByID(t, running.ID)}, execStopMasks()...)

		if err := k.app.W.Ops.Cancel(bridge.OpsCancelArgs{OpID: running.ID}); err != nil {
			t.Fatal(err)
		}
		res := wait(t, ch)
		if !res.IsError || !strings.HasPrefix(text(res), "exec stopped by user") || !strings.Contains(text(res), "starting") {
			t.Fatalf("stopped = error %v %q, want the stop sentence and the output so far", res.IsError, text(res))
		}
		row := k.waitStatus(t, running.ID, oplog.StatusCancelled)
		if row.Error == nil || *row.Error != "Stopped by user" {
			t.Fatalf("stopped row error = %v, want Stopped by user", row.Error)
		}
		k.app.Contract(t, execStopKey, "OpsService.Recent#stopped", []oplog.Record{row}, execStopMasks()...)
		assertGone(t, pid, child)
		if n := k.queueLen(t); n != 0 {
			t.Fatalf("%d approvals still open after the stop", n)
		}
	})

	t.Run("stop ignoring SIGTERM", func(t *testing.T) {
		ch := follow("term-pod")
		row := k.execRow(t, "kubectl", oplog.StatusRunning)
		pid, child := readPids(t, pids("term"))
		if err := k.app.W.Ops.Cancel(bridge.OpsCancelArgs{OpID: row.ID}); err != nil {
			t.Fatal(err)
		}
		if res := wait(t, ch); !strings.HasPrefix(text(res), "exec stopped by user") {
			t.Fatalf("stopped = %q", text(res))
		}
		assertGone(t, pid, child)
	})

	t.Run("time cap", func(t *testing.T) {
		k.setExec(t, testseam.SetExecArgs{TimeCapScale: new(0.001)}) // the 30 minute follow cap becomes 1.8 s; 180 ms fired before the fake process printed under load
		t.Cleanup(func() { k.setExec(t, testseam.SetExecArgs{}) })
		res := wait(t, follow("cap-pod"))
		if !res.IsError || !strings.Contains(text(res), "time cap for kubectl follow form") || !strings.Contains(text(res), "capped") {
			t.Fatalf("capped = error %v %q, want the cap named and the output so far", res.IsError, text(res))
		}
		row := k.execRow(t, "kubectl", oplog.StatusError)
		if row.Error == nil || !strings.Contains(*row.Error, "time cap for kubectl follow form") {
			t.Fatalf("capped row error = %v", row.Error)
		}
	})

	t.Run("curl stop", func(t *testing.T) {
		before := len(srv.Requests())
		ch := callToolAsync(sess, "exec", execCurlArgs(envID, curlCmd("GET", srv.URL+"/slow?ms=60000")))
		row := k.execRow(t, "curl", oplog.StatusRunning)
		testx.WaitUntil(t, 10*time.Second, func() bool { return len(srv.Requests()) > before })
		if err := k.app.W.Ops.Cancel(bridge.OpsCancelArgs{OpID: row.ID}); err != nil {
			t.Fatal(err)
		}
		if res := wait(t, ch); !res.IsError || !strings.HasPrefix(text(res), "exec stopped by user") {
			t.Fatalf("stopped curl = error %v %q", res.IsError, text(res))
		}
		k.waitStatus(t, row.ID, oplog.StatusCancelled)
		for _, r := range k.opsRecent(t) {
			if r.Kind == "http" && r.StartedAt >= row.StartedAt {
				t.Fatalf("a separate http row %+v ran beside the exec curl row", r)
			}
		}
	})
}

func execStopMasks() []wireapp.ContractOption {
	return []wireapp.ContractOption{flowtest.Mask("id", "startedAt", "durationMs")}
}

// execRow waits for the newest exec row of kind in status.
func (k *execFixture) execRow(t *testing.T, kind, status string) oplog.Record {
	t.Helper()
	var row oplog.Record
	testx.WaitUntil(t, 10*time.Second, func() bool {
		for _, r := range k.opsRecent(t) {
			if r.Category == oplog.CategoryExec && r.Kind == kind && r.Status == status && r.Command != nil &&
				// A running row is published before its stop handler, then again with it.
				(status != oplog.StatusRunning || r.Cancellable) {
				row = r
				return true
			}
		}
		return false
	})
	return row
}

func (k *execFixture) rowByID(t *testing.T, id string) oplog.Record {
	t.Helper()
	r, ok := k.opRow(t, id)
	if !ok {
		t.Fatalf("op row %s is gone", id)
	}
	return r
}

// readPids waits for the fake kubectl's pid file: its own pid, then its child's.
func readPids(t *testing.T, path string) (pid, child int) {
	t.Helper()
	var parts []string
	testx.WaitUntil(t, 10*time.Second, func() bool {
		b, err := os.ReadFile(path)
		parts = strings.Fields(string(b))
		return err == nil && len(parts) == 2
	})
	pid, _ = strconv.Atoi(parts[0])
	child, _ = strconv.Atoi(parts[1])
	if pid <= 0 || child <= 0 {
		t.Fatalf("pid file %v, want two pids", parts)
	}
	return pid, child
}

// assertGone waits until the process, its child and the group are gone (ESRCH); the leader is the
// group id (Setpgid).
func assertGone(t *testing.T, pid, child int) {
	t.Helper()
	gone := func(p int) bool { return syscall.Kill(p, 0) == syscall.ESRCH }
	testx.WaitUntil(t, 8*time.Second, func() bool { return gone(pid) && gone(child) && gone(-pid) })
}

// setExec moves the exec test settings; the zero args restore both.
func (f *fixture) setExec(t *testing.T, args testseam.SetExecArgs) {
	t.Helper()
	if err := f.app.Test.SetExec(context.Background(), args); err != nil {
		t.Fatal(err)
	}
}
