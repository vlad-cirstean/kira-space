package termflow_test

import (
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const (
	headlessToken = "tok-3f9a1c"
	// shortLimit outlasts the quit and restart yet ends well inside the test's wait.
	shortLimit = 4 * time.Second
)

// headlessScript starts a headless run with a typed secret on the runner and returns it once it
// printed its first line. The script waits for flag before its last lines.
func headlessScript(t *testing.T, app *wireapp.App, flag string, mod func(*scripts.CustomScriptFields)) scriptruns.Run {
	t.Helper()
	rec := recurring(t, app, "0 9 * * *", func(f *scripts.CustomScriptFields) {
		f.Command = "echo before; echo $KIRA_PARAM_TOKEN; while [ ! -e " + flag + " ]; do sleep 0.1; done; echo after; echo $KIRA_PARAM_TOKEN"
		f.Params = []scripts.Param{{Name: "token", Type: scripts.ParamText, Secret: true, Required: true}}
		f.Schedule.Enabled = false
		if mod != nil {
			mod(f)
		}
	})
	secrets := map[string][]string{"token": {headlessToken}}
	pv, err := app.W.ScriptRuns.SchedulePreview(scriptruns.ScheduleArgs{ScriptID: rec.ID, Secrets: secrets})
	if err != nil {
		t.Fatal(err)
	}
	started, err := app.W.ScriptRuns.RunScheduleNow(scriptruns.ScheduleStartArgs{
		ScheduleArgs: scriptruns.ScheduleArgs{ScriptID: rec.ID, Secrets: secrets}, Hash: pv.Hash,
	})
	if err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, wait, func() bool { return strings.Contains(logText(t, app, started.RunID), "before") })
	return waitSmart(t, app, started.RunID, "running")
}

func holdsNothing(t *testing.T, app *wireapp.App) {
	t.Helper()
	testx.WaitUntil(t, wait, func() bool { return len(held(t, app)) == 0 })
}

// A headless script runs on the runner: an app update leaves it running on the old daemon, the next
// start follows it with its masked output and its end is recorded once. Stop all, a timeout and a
// machine with no runner end it as before.
func TestHeadlessScriptSurvivesUpdate(t *testing.T) {
	t.Run("keep running", headlessKept)
	t.Run("stop all", headlessStopped)
	t.Run("timeout", headlessTimesOut)
	t.Run("no runner", headlessInProcess)
}

func headlessKept(t *testing.T) {
	flag := filepath.Join(t.TempDir(), "go")
	app := wireapp.New(t, wireapp.WithRunner())
	t.Cleanup(func() { _ = os.WriteFile(flag, nil, 0o644) })
	run := headlessScript(t, app, flag, nil)

	items := held(t, app)
	if len(items) != 1 || items[0].Kind != proto.TagScript || items[0].Owner != run.ID {
		t.Fatalf("runner holds %+v, want one script owned by run %s", items, run.ID)
	}
	st, err := app.W.Lifecycle.QuitStatus()
	if err != nil {
		t.Fatal(err)
	}
	if st.Scripts != 1 || st.Keepable != 1 {
		t.Fatalf("QuitStatus = %+v, want one script kept by Keep running", st)
	}

	// A second quit and adopt cycle must keep the sealed mask the first adopt carried over.
	for _, next := range []string{"flow-next", "flow-next-2"} {
		app.Update(t, next)
		again, err := app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: run.ID})
		if err != nil || again.State != "running" || again.Outcome != nil {
			t.Fatalf("after the update to %s the run = %+v, %v, want the same run still running", next, again, err)
		}
	}
	if err := os.WriteFile(flag, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	done := waitSmart(t, app, run.ID, "done")
	if done.Outcome == nil || done.Outcome.ExitCode == nil || *done.Outcome.ExitCode != 0 || done.Outcome.Source != "exit" {
		t.Fatalf("finished run = %+v, want exit 0 from the exit", done.Outcome)
	}
	testx.WaitUntil(t, wait, func() bool { return strings.Contains(logText(t, app, run.ID), "after") })
	page, err := app.W.ScriptRuns.ReadLog(scriptruns.ReadLogArgs{ID: run.ID})
	if err != nil {
		t.Fatal(err)
	}
	var texts []string
	for i, c := range page.Chunks {
		if i > 0 && c.Seq != page.Chunks[i-1].Seq+1 {
			t.Fatalf("log seqs %d then %d, want contiguous across the update", page.Chunks[i-1].Seq, c.Seq)
		}
		texts = append(texts, c.Text)
	}
	if got := strings.Join(texts, "|"); strings.Contains(got, headlessToken) || strings.Count(got, "••••") != 2 ||
		!strings.HasPrefix(got, "before|") || !strings.HasSuffix(got, "|after|••••") {
		t.Fatalf("log = %q, want before, masked, after, masked", got)
	}
	app.Contract(t, "script-headless-reattach", "ScriptRunsService.Get#done", done, flowtest.Mask("createdAt", "startedAt", "finishedAt", "hash", "durationMs", "command"))
	app.Contract(t, "script-headless-reattach", "ScriptRunsService.ReadLog", page)
	holdsNothing(t, app)
}

func headlessStopped(t *testing.T) {
	flag := filepath.Join(t.TempDir(), "go")
	app := wireapp.New(t, wireapp.WithRunner())
	t.Cleanup(func() { _ = os.WriteFile(flag, nil, 0o644) })
	run := headlessScript(t, app, flag, nil)

	quitStoppingAll(t, app)
	app.Update(t, "flow-next")
	ended, err := app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: run.ID})
	if err != nil || ended.State == "running" || ended.Outcome == nil || ended.Outcome.Source != "restart" || !strings.Contains(ended.Outcome.Reason, "quit") {
		t.Fatalf("run after Stop all = %+v, %v, want ended by the quit", ended, err)
	}
	if left := held(t, app); len(left) != 0 {
		t.Fatalf("runner holds %+v after Stop all, want nothing", left)
	}
}

func headlessTimesOut(t *testing.T) {
	flag := filepath.Join(t.TempDir(), "go")
	app := wireapp.New(t, wireapp.WithRunner(), wireapp.WithScheduleTimeout(shortLimit))
	t.Cleanup(func() { _ = os.WriteFile(flag, nil, 0o644) })
	run := headlessScript(t, app, flag, nil)

	app.Update(t, "flow-next")
	ended := waitSmart(t, app, run.ID, "failed")
	if ended.Outcome == nil || ended.Outcome.Source != "timeout" {
		t.Fatalf("run = %+v, want the limit counted from the first start", ended.Outcome)
	}
	holdsNothing(t, app)
}

func headlessInProcess(t *testing.T) {
	flag := filepath.Join(t.TempDir(), "go")
	app := wireapp.New(t)
	t.Cleanup(func() { _ = os.WriteFile(flag, nil, 0o644) })
	run := headlessScript(t, app, flag, nil)

	app.RestartAfter(nil)
	ended, err := app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: run.ID})
	if err != nil || ended.State == "running" || ended.Outcome == nil || ended.Outcome.Source != "restart" {
		t.Fatalf("in-process run after a restart = %+v, %v, want ended by the restart", ended, err)
	}
}
