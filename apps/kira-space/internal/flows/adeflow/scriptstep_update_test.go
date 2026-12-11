package adeflow_test

import (
	"database/sql"
	"os"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Contract ade-script-step-reattach: tests/ui/ade-v2-script-step-reattach.spec.ts reads these.

// scriptStepFixture is a task whose script step "check" prints before, waits for flag("go") on the
// runner, then prints after and drops flag("after"); step "two" follows it. The step is running
// with its first line stored when it returns.
func scriptStepFixture(t *testing.T, limit string, opts ...flowharness.Opt) (*runFixture, func(string) string) {
	t.Helper()
	flag := holdDir(t)
	cmd := "'echo $$ > " + flag("pid") + "; echo before; while [ ! -e " + flag("go") + " ]; do sleep 0.1; done; echo after; : > " + flag("after") + "'"
	f := newRunFixtureWith(t, []fakeagent.Action{{Name: "done"}}, scriptStepLimit("check", cmd, limit)+agentStep("two", ""), opts...)
	releaseHolds(t, flag, "go")
	f.start(t, "feat/api-script")
	run := waitRun(t, f.app, f.taskID, "check", "running")
	testx.WaitUntil(t, waitFor, func() bool { return strings.Contains(logText(t, f.app, "run", run.ID), "before") })
	return f, flag
}

func writeFlag(t *testing.T, flag func(string) string, name string) {
	t.Helper()
	if err := os.WriteFile(flag(name), nil, 0o644); err != nil {
		t.Fatal(err)
	}
}

func fileExists(path string) bool { _, err := os.Stat(path); return err == nil }

// A script step runs on the runner: an app update leaves it running, the next start follows it
// with the output it already stored, its end is recorded once and the step after it then starts.
// Stop all at the quit ends it as a restart.
func TestScriptStepSurvivesUpdate(t *testing.T) {
	t.Run("keep running", func(t *testing.T) {
		f, flag := scriptStepFixture(t, "1m", flowharness.WithRunner())
		run, _ := latestRun(t, f.app, f.taskID, "check")
		held := f.app.W.AgentRunner.Held()
		if len(held) != 1 || held[0].Kind != proto.TagRun || held[0].Owner != run.ID {
			t.Fatalf("runner holds %+v, want the step's session", held)
		}
		st, err := f.app.W.Lifecycle.QuitStatus()
		if err != nil {
			t.Fatal(err)
		}
		if st.Agents != 0 || st.Runs != 1 || st.Keepable != 1 {
			t.Fatalf("QuitStatus = %+v, want one keepable run", st)
		}

		f.app.Update(t, "flow-next")
		running := waitRun(t, f.app, f.taskID, "check", "running")
		if running.ID != run.ID {
			t.Fatalf("run after the update = %+v, want %s still running", running, run.ID)
		}
		f.app.Contract(t, "ade-script-step-reattach", "AdeTaskService.Run#check-running", running,
			flowharness.Mask("startedAt", "finishedAt", "sessionId", "createdAt"))
		f.app.Update(t, "flow-third")
		waitRun(t, f.app, f.taskID, "check", "running")

		writeFlag(t, flag, "go")
		done := waitRun(t, f.app, f.taskID, "check", "done")
		if done.ID != run.ID || done.Outcome == nil || done.Outcome.Source != "exit" || done.Outcome.ExitCode == nil || *done.Outcome.ExitCode != 0 {
			t.Fatalf("run = %+v, want %s done by exit 0", done, run.ID)
		}
		out := logText(t, f.app, "run", run.ID)
		if strings.Count(out, "before") != 1 || strings.Count(out, "after") != 1 || strings.Index(out, "before") > strings.Index(out, "after") {
			t.Fatalf("step log = %q, want before then after, once each", out)
		}
		f.app.Contract(t, "ade-script-step-reattach", "AdeTaskService.ReadLog#check-done", strings.Split(strings.TrimSpace(out), "\n"))
		f.app.Contract(t, "ade-script-step-reattach", "AdeTaskService.Run#check-done", done,
			flowharness.Mask("startedAt", "finishedAt", "sessionId", "createdAt"))
		if two := waitRun(t, f.app, f.taskID, "two", "done"); two.Outcome == nil || two.Outcome.Source != "agent" {
			t.Fatalf("next step = %+v, want it started on the script's result", two)
		}
		testx.WaitUntil(t, waitFor, func() bool { return len(f.app.W.AgentRunner.Held()) == 0 })
	})

	t.Run("ends while closed", func(t *testing.T) {
		f, flag := scriptStepFixture(t, "1m", flowharness.WithRunner())
		run, _ := latestRun(t, f.app, f.taskID, "check")
		f.app.UpdateAfter(t, "flow-next", func(*sql.DB) {
			writeFlag(t, flag, "go")
			testx.WaitUntil(t, waitFor, func() bool { return fileExists(flag("after")) })
		})
		done := waitRun(t, f.app, f.taskID, "check", "done")
		if done.ID != run.ID {
			t.Fatalf("run = %+v, want %s settled", done, run.ID)
		}
		if out := logText(t, f.app, "run", run.ID); strings.Count(out, "before") != 1 || strings.Count(out, "after") != 1 {
			t.Fatalf("step log = %q, want before and after once each", out)
		}
		waitRun(t, f.app, f.taskID, "two", "done")
	})

	t.Run("limit counts from the start", func(t *testing.T) {
		f, flag := scriptStepFixture(t, "1m", flowharness.WithRunner())
		run, _ := latestRun(t, f.app, f.taskID, "check")
		pid := atoi(t, readTrim(t, flag("pid")))
		f.app.UpdateAfter(t, "flow-next", func(db *sql.DB) {
			if _, err := db.Exec(`UPDATE ade_runs SET started_at = started_at - 3600000 WHERE id = ?`, run.ID); err != nil {
				t.Fatal(err)
			}
		})
		failed := waitRun(t, f.app, f.taskID, "check", "failed", "stuck")
		if o := failed.Outcome; o == nil || o.Source != "timeout" || failed.ID != run.ID {
			t.Fatalf("run = %+v, want the timeout outcome", failed)
		}
		testx.WaitUntil(t, waitFor, func() bool { return dead(pid) && len(f.app.W.AgentRunner.Held()) == 0 })
		if _, queued := latestRun(t, f.app, f.taskID, "two"); queued {
			t.Fatal("the step after a timed out script started")
		}
	})

	t.Run("stop", func(t *testing.T) {
		f, flag := scriptStepFixture(t, "1m", flowharness.WithRunner())
		run, _ := latestRun(t, f.app, f.taskID, "check")
		pid := atoi(t, readTrim(t, flag("pid")))
		f.app.Update(t, "flow-next")
		waitRun(t, f.app, f.taskID, "check", "running")
		if err := f.app.W.AdeTask.StopRun(ctx, adewire.RunArgs{RunID: run.ID}); err != nil {
			t.Fatal(err)
		}
		stopped := waitRun(t, f.app, f.taskID, "check", "stuck")
		if o := stopped.Outcome; o == nil || o.Status != "cancelled" || o.Source != "user" {
			t.Fatalf("run = %+v, want cancelled by the user", stopped)
		}
		testx.WaitUntil(t, waitFor, func() bool { return dead(pid) && len(f.app.W.AgentRunner.Held()) == 0 })
		if _, queued := latestRun(t, f.app, f.taskID, "two"); queued {
			t.Fatal("the step after a stopped script started")
		}
	})

	t.Run("stop all", func(t *testing.T) {
		f, flag := scriptStepFixture(t, "1m", flowharness.WithRunner())
		pid := atoi(t, readTrim(t, flag("pid")))
		f.app.W.Work.SetQuitStops(true)
		f.app.Update(t, "flow-next")
		stuck := waitRun(t, f.app, f.taskID, "check", "stuck", "failed")
		if o := stuck.Outcome; o == nil || o.Source != "restart" || !strings.Contains(o.Reason, "closed while it ran") {
			t.Fatalf("run = %+v, want the restart reason", stuck)
		}
		testx.WaitUntil(t, waitFor, func() bool { return dead(pid) })
		if held := f.app.W.AgentRunner.Held(); len(held) != 0 {
			t.Fatalf("runner holds %+v after Stop all, want nothing", held)
		}
	})

	t.Run("no runner", func(t *testing.T) {
		f, _ := scriptStepFixture(t, "1m")
		f.app.Restart()
		stuck := waitRun(t, f.app, f.taskID, "check", "stuck", "failed")
		if o := stuck.Outcome; o == nil || o.Source != "restart" {
			t.Fatalf("run = %+v, want it ended by the restart as before", stuck)
		}
	})
}

func readTrim(t *testing.T, path string) string {
	t.Helper()
	var raw []byte
	testx.WaitUntil(t, waitFor, func() bool {
		var err error
		raw, err = os.ReadFile(path)
		return err == nil && strings.TrimSpace(string(raw)) != ""
	})
	return strings.TrimSpace(string(raw))
}
