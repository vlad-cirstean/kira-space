package notifyflow_test

import (
	"context"
	"encoding/json"
	"os/exec"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentnotify"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/hostcall"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

var ctx = context.Background()

const waitFor = 20 * time.Second

// note is an agent notification as the shell was asked to show it.
type note struct {
	ID, Title, Body                         string
	Kind                                    agentnotify.Kind
	TerminalID, WindowKey, RecordID, TaskID string
	ScriptRunID                             string
}

// recSink reads the agent notes the shell was asked to show, from its creation on.
type recSink struct {
	app  *wireapp.App
	skip int
}

func newSink(app *wireapp.App) *recSink {
	return &recSink{app: app, skip: len(app.Notifications.Shown())}
}

func (s *recSink) all() []note {
	var out []note
	for _, n := range s.app.Notifications.Shown()[s.skip:] {
		// Prompt notes share the shell; only the agent notifier's count here.
		if n.Thread != "kira-agents" {
			continue
		}
		out = append(out, note{
			ID: n.ID, Title: n.Title, Body: n.Body, Kind: agentnotify.Kind(n.Data["kind"]),
			TerminalID: n.Data["terminalId"], WindowKey: n.Data["windowKey"], RecordID: n.Data["recordId"],
			TaskID: n.Data["taskId"], ScriptRunID: n.Data["scriptRunId"],
		})
	}
	return out
}

// ofKind returns the notes of one kind.
func (s *recSink) ofKind(k agentnotify.Kind) []note {
	var out []note
	for _, n := range s.all() {
		if n.Kind == k {
			out = append(out, n)
		}
	}
	return out
}

// only fails unless exactly one note was posted, and returns it.
func (s *recSink) only(t *testing.T) note {
	t.Helper()
	got := s.all()
	if len(got) != 1 {
		t.Fatalf("notes = %+v, want exactly one", got)
	}
	return got[0]
}

func (s *recSink) none(t *testing.T) {
	t.Helper()
	if got := s.all(); len(got) != 0 {
		t.Fatalf("notes = %+v, want none", got)
	}
}

// newApp boots the app behind another application.
func newApp(t *testing.T, opts ...wireapp.Opt) (*wireapp.App, *recSink) {
	t.Helper()
	app := wireapp.New(t, opts...)
	app.Focus.Blur()
	return app, newSink(app)
}

// setCooldown replaces how long a terminal stays quiet after a note.
func setCooldown(d time.Duration) wireapp.Opt { return wireapp.WithNotifyCooldown(d) }

// click is the user clicking a note.
func click(t *testing.T, app *wireapp.App, n note) {
	t.Helper()
	app.Os(t, hostcall.OsEvent{Event: hostcall.OsNotificationClick, ID: n.ID})
}

func importRepo(t *testing.T, app *wireapp.App, dir string) model.CodeRepo {
	t.Helper()
	rec, err := app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: dir})
	if err != nil {
		t.Fatalf("ImportRepo %s: %v", dir, err)
	}
	return rec
}

// openAgent opens a Claude Code terminal tab in window, as the renderer does.
func openAgent(t *testing.T, app *wireapp.App, id, cwd string) {
	t.Helper()
	if _, err := app.W.Terminal.Open(terminal.OpenArgs{
		TerminalID: id, WindowKey: app.FirstWindow(), Cwd: cwd, Cols: 100, Rows: 30,
		Command: "claude", LaunchKind: terminal.LaunchKindAgent,
	}); err != nil {
		t.Fatalf("Terminal.Open %s: %v", id, err)
	}
}

// hook pipes one hook payload through the real shim, as a running claude does; the flush waits for
// the hub worker.
func hook(t *testing.T, app *wireapp.App, terminalID, payload string) {
	t.Helper()
	res, err := app.Test.AgentHooks(ctx, testseam.AgentHooksArgs{Provider: "claude", TerminalID: terminalID, Command: "claude"})
	if err != nil {
		t.Fatalf("AgentHooks: %v", err)
	}
	if !res.Running || len(res.Env) == 0 {
		t.Fatalf("hooks not running: %+v", res)
	}
	cmd := exec.Command(filepath.Join(filepath.Dir(res.SettingsPath), "hook"))
	for name, value := range app.Dirs.Env() {
		cmd.Env = append(cmd.Env, name+"="+value)
	}
	cmd.Env = append(cmd.Env, res.Env...)
	cmd.Stdin = strings.NewReader(payload)
	if out, err := cmd.CombinedOutput(); err != nil {
		t.Fatalf("hook shim: %v\n%s", err, out)
	}
	if err := app.Test.FlushAgentHooks(ctx); err != nil {
		t.Fatalf("FlushAgentHooks: %v", err)
	}
}

func stop(t *testing.T, app *wireapp.App, id, cwd, reply string) {
	t.Helper()
	hook(t, app, id, `{"hook_event_name":"Stop","session_id":"s","cwd":`+quote(cwd)+`,"last_assistant_message":`+quote(reply)+`}`)
}

func event(t *testing.T, app *wireapp.App, id, name string) {
	t.Helper()
	hook(t, app, id, `{"hook_event_name":"`+name+`","session_id":"s"}`)
}

func quote(s string) string {
	b, err := json.Marshal(s)
	if err != nil {
		panic(err)
	}
	return string(b)
}

func focus(t *testing.T, app *wireapp.App, f bridge.ReportFocusArgs) {
	t.Helper()
	f.WindowKey = app.FirstWindow()
	if err := app.W.AgentNotifySvc.ReportFocus(f); err != nil {
		t.Fatalf("ReportFocus: %v", err)
	}
}

func setNotify(t *testing.T, app *wireapp.App, p model.AgentPatch) {
	t.Helper()
	if _, err := app.W.Settings.Set(bridge.SettingsSetArgs{Patch: model.SettingsPatch{Agent: &p}}); err != nil {
		t.Fatalf("Settings.Set: %v", err)
	}
}

func off() *bool { v := false; return &v }

func claude(app *wireapp.App, byRepo map[string][]fakeagent.Action) {
	app.Scenario(fakeagent.Scenario{Claude: byRepo})
}

func cloneWithMain(app *wireapp.App, dir string) *rig.Repo {
	name := filepath.Base(dir)
	bare := app.NewBare(name + "-remote")
	seed := app.NewRepo(name + "-seed")
	seed.Commit("base", map[string]string{"base.txt": "base\n"})
	bare.PushFrom(seed)
	return bare.Clone(dir)
}

// adeTask imports a clone and creates the task "Fix login".
func adeTask(t *testing.T, app *wireapp.App) (adewire.Task, model.CodeRepo) {
	t.Helper()
	repo := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Fix login", CodeRepoIDs: []string{rec.ID}})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	return task, rec
}

// openAgent2 opens a manual step or take-over launch's terminal, as the renderer does.
func openAgent2(t *testing.T, app *wireapp.App, l adewire.Launch) {
	t.Helper()
	if _, err := app.W.Terminal.Open(terminal.OpenArgs{
		TerminalID: l.TerminalID, WindowKey: app.FirstWindow(), Cwd: l.Cwd, Cols: 100, Rows: 30,
		Command: l.Command, LaunchKind: terminal.LaunchKindAgent,
	}); err != nil {
		t.Fatalf("Terminal.Open %s: %v", l.Command, err)
	}
}
