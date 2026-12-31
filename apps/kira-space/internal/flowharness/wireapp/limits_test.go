package wireapp_test

import (
	"slices"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentsvc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/sessionrestore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func TestEffectSessionRestoreWindow(t *testing.T) {
	app := wireapp.New(t, wireapp.WithSessionRestoreWindow(time.Millisecond))
	time.Sleep(10 * time.Millisecond)
	if st := must[sessionrestore.State](t)(app.W.SessionRestore.State(ctx)); st.Open {
		t.Fatalf("restore offer still open: %+v", st)
	}
}

func TestEffectTrackerGrace(t *testing.T) {
	app := wireapp.New(t, wireapp.WithTrackerGrace(time.Second))
	_, _, launch := startTask(t, app)
	must[testseam.TrackerComposeResult](t)(app.Test.TrackerCompose(ctx, testseam.TrackerComposeArgs{
		TerminalID: launch.TerminalID, Cwd: launch.Cwd, Command: launch.Command,
	}))
	found := func() bool {
		args := testseam.TrackerStateArgs{TerminalID: launch.TerminalID}
		return must[testseam.TrackerStateResult](t)(app.Test.TrackerState(ctx, args)).Found
	}
	if !found() {
		t.Fatal("the composed session is not tracked")
	}
	// No terminal ever opened, so the end of the grace window drops it.
	testx.WaitUntil(t, effectWait, func() bool { return !found() })
}

func TestEffectTaskRequestWait(t *testing.T) {
	app := wireapp.New(t, wireapp.WithTaskRequestWait(time.Second))
	task := must[adewire.Task](t)(app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "parent"}))
	confirm := true
	must[model.Settings](t)(app.W.Settings.Set(bridge.SettingsSetArgs{
		Patch: model.SettingsPatch{Agent: &model.AgentPatch{ConfirmTaskCreate: &confirm}},
	}))
	grant := must[testseam.Grant](t)(app.Test.AgentGrant(ctx, testseam.AgentGrantArgs{
		Space: true, Role: "orchestrator", Spawn: true, TaskID: task.ID, SessionID: "s", ConfirmCreate: true,
	}))
	start := time.Now()
	res := must[*mcp.CallToolResult](t)(app.AgentTools(grant).CallTool(ctx, &mcp.CallToolParams{
		Name: "create_task", Arguments: map[string]any{"title": "child", "brief": "do it"},
	}))
	if waited := time.Since(start); waited < time.Second || waited > effectWait {
		t.Fatalf("create_task answered after %s: %+v", waited, res.Content[0])
	}
}

func TestEffectScheduleTimeout(t *testing.T) {
	app := wireapp.New(t, wireapp.WithScheduleTimeout(time.Second))
	rec := must[scripts.CustomScript](t)(app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{
		Name: "tick", Kind: scripts.KindScript, Command: "sleep 60", Color: "blue",
		Schedule: &scripts.Schedule{Cron: "0 9 * * *", Timezone: "UTC"},
	}}))
	args := scriptruns.ScheduleArgs{ScriptID: rec.ID}
	pv := must[scriptruns.Preview](t)(app.W.ScriptRuns.SchedulePreview(args))
	started := must[scriptruns.Started](t)(app.W.ScriptRuns.RunScheduleNow(scriptruns.ScheduleStartArgs{ScheduleArgs: args, Hash: pv.Hash}))
	var run scriptruns.Run
	testx.WaitUntil(t, effectWait, func() bool {
		run = must[scriptruns.Run](t)(app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: started.RunID}))
		return run.State == "failed"
	})
	if run.Outcome == nil || run.Outcome.Source != "timeout" {
		t.Fatalf("outcome: %+v", run.Outcome)
	}
}

func TestEffectProviders(t *testing.T) {
	app := wireapp.New(t, wireapp.WithProvider(testopts.ProviderFake))
	list := must[[]agentsvc.Entry](t)(app.W.AgentSvc.List())
	if !slices.ContainsFunc(list, func(e agentsvc.Entry) bool { return e.ID == testopts.ProviderFake }) {
		t.Fatalf("providers: %+v", list)
	}
}

func TestEffectRunnerAndStandInHost(t *testing.T) {
	bare := wireapp.New(t)
	if _, err := bare.Test.RunnerHeld(ctx, testseam.RunnerHeldArgs{}); err == nil {
		t.Fatal("a runner without the option")
	}
	if _, err := bare.Test.HostState(ctx); err == nil {
		t.Fatal("a stand-in host without the option")
	}
	runner := wireapp.New(t, wireapp.WithRunner())
	must[testseam.RunnerHeldResult](t)(runner.Test.RunnerHeld(ctx, testseam.RunnerHeldArgs{}))
	if _, err := runner.Test.HostState(ctx); err == nil {
		t.Fatal("a stand-in host with the runner alone")
	}
	app := wireapp.New(t, wireapp.WithHosts())
	must[testseam.RunnerHeldResult](t)(app.Test.RunnerHeld(ctx, testseam.RunnerHeldArgs{}))
	must[testseam.HostStateResult](t)(app.Test.HostState(ctx))
}

func TestEffectChangeRequestSync(t *testing.T) {
	forge := fakehost.New()
	var zero int64
	app := wireapp.New(t, wireapp.WithGitHost(forge), wireapp.WithoutGh(),
		wireapp.WithChangeRequestSync(testopts.CRSync{Enabled: true, StartDelayMs: &zero, MinGapMs: &zero}))
	forgeRepo(t, app, app.OpenGitStream())
	// Nothing asked for a sync.
	testx.WaitUntil(t, effectWait, func() bool { return forge.Count("Page:") > 0 })
}
