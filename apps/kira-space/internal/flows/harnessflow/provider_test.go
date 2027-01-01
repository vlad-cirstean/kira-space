package harnessflow_test

import (
	"context"
	"database/sql"
	"encoding/json"
	"errors"
	"fmt"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentusage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"os"
	"path/filepath"
	"reflect"
	"regexp"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/appsettings"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeprovider"
	coreharness "github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/testx"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

var ctx = context.Background()

const (
	waitFor = 20 * time.Second
	window  = "w-main"
)

func setProvider(t *testing.T, app *wireapp.App, id string) {
	t.Helper()
	patch := model.SettingsPatch{Agent: &model.AgentPatch{AgentPatch: appsettings.AgentPatch{Provider: &id}}}
	if _, err := app.W.Settings.Set(bridge.SettingsSetArgs{Patch: patch}); err != nil {
		t.Fatalf("set agent.provider %s: %v", id, err)
	}
}

func claudeCalls(t *testing.T, app *wireapp.App) int {
	t.Helper()
	files, err := filepath.Glob(filepath.Join(app.FakeDir, "*.args"))
	if err != nil {
		t.Fatal(err)
	}
	n := 0
	for _, f := range files {
		if !strings.HasPrefix(filepath.Base(f), fakeagent.Persona) {
			n++
		}
	}
	return n
}

func wantGone(t *testing.T, err error) {
	t.Helper()
	var ie *ipcerr.Error
	if !errors.As(err, &ie) || ie.Code != string(ipcerr.CodeConflict) || ie.Message != i18n.T("backend.core.agent.providerGone.body", nil) {
		t.Fatalf("err = %v, want the provider gone conflict", err)
	}
}

// TestSecondProviderRegistered: a second provider chosen via agent.provider runs a smart script and
// the ADE unchanged; stored conversations keep theirs.
func TestSecondProviderRegistered(t *testing.T) {
	app := wireapp.New(t, wireapp.WithProvider(testopts.ProviderFake), wireapp.WithTrackerGrace(time.Second))
	app.SetHermetic(t, true) // the fake's --hermetic flag is judged below; hermetic is off by default
	usage := agentUsage(t, app)

	setProvider(t, app, fakeprovider.ID)
	info, err := app.W.AgentSvc.Info()
	if err != nil {
		t.Fatal(err)
	}
	if info.ID != "fake" || info.DefaultModel != "fast" || len(info.Models) != 2 || info.Models[1].ID != "deep" ||
		info.Command != fakeagent.Persona || info.Hooks || info.Usage {
		t.Fatalf("Info = %+v, want the fake provider with no hooks or usage", info)
	}

	app.Contract(t, "agent", "AgentService.Info#fake", info)

	// 2) A smart script runs headless on the fake with its own model; the run keeps the provider.
	rec, err := app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{
		Name: "ask", Kind: scripts.KindSmart, Command: "Say hi", Color: "blue", Smart: &scripts.Smart{Model: "deep"},
	}})
	if err != nil {
		t.Fatal(err)
	}
	args := scriptruns.RunArgs{ScriptID: rec.ID}
	pv, err := app.W.ScriptRuns.Preview(args)
	if err != nil {
		t.Fatalf("Preview: %v", err)
	}
	started, err := app.W.ScriptRuns.Start(scriptruns.StartArgs{RunArgs: args, Hash: pv.Hash})
	if err != nil {
		t.Fatalf("Start: %v", err)
	}
	var smart scriptruns.Run
	testx.WaitUntil(t, waitFor, func() bool {
		smart, _ = app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: started.RunID})
		return smart.State == "done"
	})
	if smart.Provider != "fake" || smart.SessionID == "" || smart.Outcome == nil {
		t.Fatalf("smart run = %+v, want a done run of the fake", smart)
	}
	head := fakeAgent(t, app).Headless
	if len(head) != 1 || head[0].Model != "deep" || !strings.Contains(head[0].Prompt, "Say hi") {
		t.Fatalf("fake headless calls = %+v, want one at model deep", head)
	}

	app.RestartAfter(func(db *sql.DB) {
		if _, err := db.Exec(`UPDATE script_runs SET resume_id = session_id WHERE id = ?`, smart.ID); err != nil {
			t.Fatal(err)
		}
	})

	// 3) The ADE: an interactive session, with no hooks to compose.
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	repoRec, err := app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: repo.Dir})
	if err != nil {
		t.Fatal(err)
	}
	tk := task(t, app, repoRec.ID, "flow")
	step := app.LaunchAgentOn(t, tk.ID, repoRec.ID, "feat/api-work")
	if !strings.HasPrefix(step.Command, fakeagent.Persona+" --session ") || strings.Contains(step.Command, "--settings") {
		t.Fatalf("interactive command = %q, want the fake's, composed with no hook settings", step.Command)
	}
	app.OpenLaunch(t, step)
	testx.WaitUntil(t, waitFor, func() bool { return sessionByID(t, app, step.SessionID).State == "running" })
	if s := sessionByID(t, app, step.SessionID); s.Provider != "fake" {
		t.Fatalf("interactive session = %+v, want the fake's", s)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		b, _ := os.ReadFile(filepath.Join(app.FakeDir, fakeagent.Persona+"-1.args"))
		return strings.HasPrefix(string(b), "--session\n")
	})
	if got := agentUsage(t, app); !reflect.DeepEqual(got, usage) {
		t.Fatalf("usage = %+v, want %+v: the fake feeds none", got, usage)
	}
	if n := claudeCalls(t, app); n != 0 {
		t.Fatalf("fake claude saw %d calls while the fake provider was active", n)
	}

	// 4) Back on claude, stored conversations still resume on the fake; new work runs on claude.
	setProvider(t, app, "claude")
	if err := app.W.Terminal.Close(terminal.CloseArgs{TerminalID: step.TerminalID}); err != nil {
		t.Fatal(err)
	}
	stored := sessionByID(t, app, step.SessionID)
	testx.WaitUntil(t, waitFor, func() bool { return sessionByID(t, app, step.SessionID).State == "stopped" })
	launch, err := app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: step.SessionID})
	if err != nil {
		t.Fatal(err)
	}
	if want := fakeagent.Persona + " --resume " + stored.AgentSessionID + " --hermetic"; sansFolderDenies(launch.Command) != want {
		t.Fatalf("take over command = %q, want %q", launch.Command, want)
	}
	resume, err := app.W.ScriptRuns.ResumeCommand(scriptruns.ResumeCommandArgs{RunID: smart.ID})
	if err != nil || resume.Command != fakeagent.Persona+" --resume "+smart.SessionID+" --hermetic" || resume.Token != "" {
		t.Fatalf("ResumeCommand = %+v, %v, want the fake's", resume, err)
	}
	// A resumed smart run keeps its provider: the fake renders the grant config.
	renders := fakeAgent(t, app).MCPConfigs
	resumed, err := app.W.ScriptRuns.Resume(scriptruns.IDArgs{ID: smart.ID})
	if err != nil {
		t.Fatalf("Resume: %v", err)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		r, _ := app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: resumed.RunID})
		return r.State == "done"
	})
	if got := fakeAgent(t, app); got.Headless[len(got.Headless)-1].Resume != smart.SessionID || got.MCPConfigs != renders+1 {
		t.Fatalf("headless = %+v, renders = %d (was %d), want the resume on the fake, rendered by it", got.Headless, got.MCPConfigs, renders)
	}

	// 5) An unknown id falls back to claude; a gone stored provider is reported.
	setProvider(t, app, "nope")
	info, err = app.W.AgentSvc.Info()
	if err != nil || info.ID != "claude" {
		t.Fatalf("Info with an unknown provider id = %+v, %v, want claude", info, err)
	}
	app.Unregister()
	app.Restart()
	info, err = app.W.AgentSvc.Info()
	if err != nil || info.ID != "claude" {
		t.Fatalf("Info after the provider is gone = %+v, %v, want claude", info, err)
	}
	_, err = app.W.ScriptRuns.ResumeCommand(scriptruns.ResumeCommandArgs{RunID: smart.ID})
	wantGone(t, err)
	_, err = app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: step.SessionID})
	wantGone(t, err)
}

func agentUsage(t *testing.T, app *wireapp.App) agentusage.Snapshot {
	t.Helper()
	snap, err := app.W.AgentUsageSvc.Get()
	if err != nil {
		t.Fatal(err)
	}
	return snap
}

// fakeAgent is what the running backend's fake provider was asked; it starts empty with each one.
func fakeAgent(t *testing.T, app *wireapp.App) testseam.FakeAgentResult {
	t.Helper()
	got, err := app.Test.FakeAgent(context.Background())
	if err != nil {
		t.Fatalf("FakeAgent: %v", err)
	}
	return got
}

// cloneWithMain returns a clone of a fresh bare remote holding one commit on main.
func cloneWithMain(app *wireapp.App, dir string) (*rig.Repo, *rig.Bare) {
	name := filepath.Base(dir)
	bare := app.NewBare(name + "-remote")
	seed := app.NewRepo(name + "-seed")
	seed.Commit("base", map[string]string{"base.txt": "base\n"})
	bare.PushFrom(seed)
	return bare.Clone(dir), bare
}

func branchOf(t *testing.T, app *wireapp.App, taskID, repoID string) adewire.Branch {
	t.Helper()
	b, err := app.W.AdeTask.Board(ctx)
	if err != nil {
		t.Fatal(err)
	}
	for _, br := range b.Branches {
		if br.TaskID == taskID && br.CodeRepoID == repoID {
			return br
		}
	}
	t.Fatalf("board has no branch of task %s in repo %s", taskID, repoID)
	return adewire.Branch{}
}

func sessionByID(t *testing.T, app *wireapp.App, id string) adewire.Session {
	t.Helper()
	res, err := app.W.AdeTask.Sessions(ctx)
	if err != nil {
		t.Fatal(err)
	}
	for _, s := range res.Sessions {
		if s.ID == id {
			return s
		}
	}
	return adewire.Session{}
}

func task(t *testing.T, app *wireapp.App, repoID, name string) adewire.Task {
	t.Helper()
	tk, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Task " + name, CodeRepoIDs: []string{repoID}})
	if err != nil {
		t.Fatal(err)
	}
	return tk
}

func personaArgs(t *testing.T, app *wireapp.App) string {
	t.Helper()
	files, _ := filepath.Glob(filepath.Join(app.FakeDir, fakeagent.Persona+"-*.args"))
	var best string
	var bestN int
	for _, f := range files {
		var n int
		if _, err := fmt.Sscanf(filepath.Base(f), fakeagent.Persona+"-%d.args", &n); err == nil && n >= bestN {
			best, bestN = f, n
		}
	}
	if best == "" {
		return ""
	}
	b, _ := os.ReadFile(best)
	return string(b)
}

// TestLeanProviderSeams: a provider with only the roles a minimal agent needs.
func TestLeanProviderSeams(t *testing.T) {
	app := wireapp.New(t, wireapp.WithProvider(testopts.ProviderFake, testopts.ProviderLean), wireapp.WithTrackerGrace(time.Second))
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	repoRec, err := app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: repo.Dir})
	if err != nil {
		t.Fatal(err)
	}
	setProvider(t, app, fakeprovider.LeanID)

	// Env-carried config: the command line has none, the agent process has it.
	manual := task(t, app, repoRec.ID, "manual")
	step := app.LaunchAgentOn(t, manual.ID, repoRec.ID, "feat/lean-manual")
	if sansFolderDenies(step.Command) != fakeagent.Persona+" lean" {
		t.Fatalf("interactive command = %q, want the bare lean launch", step.Command)
	}
	if s := sessionByID(t, app, step.SessionID); s.AgentSessionID != "" {
		t.Fatalf("session id before launch = %q, want none", s.AgentSessionID)
	}
	open := func(id, command, token string) error {
		_, err := app.W.Terminal.Open(terminal.OpenArgs{
			TerminalID: id, Cwd: step.Cwd, Cols: 100, Rows: 30, WindowKey: window,
			Command: command, LaunchKind: terminal.LaunchKindAgent, AgentLaunchToken: token,
		})
		return err
	}
	if err := open(step.TerminalID, step.Command, ""); err != nil {
		t.Fatal(err)
	}
	sessions := filepath.Join(app.FakeDir, fakeagent.LeanSessions)
	var line []byte
	testx.WaitUntil(t, waitFor, func() bool {
		line, _ = os.ReadFile(sessions)
		return len(line) > 0 && strings.Contains(personaArgs(t, app), fakeprovider.LeanEnv)
	})
	var learned fakeagent.LeanSession
	if err := json.Unmarshal(line, &learned); err != nil {
		t.Fatal(err)
	}

	// Late session id: unknown at stop, resume refused; known once the agent reports it.
	if err := os.Remove(sessions); err != nil {
		t.Fatal(err)
	}
	if err := app.W.Terminal.Close(terminal.CloseArgs{TerminalID: step.TerminalID}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return sessionByID(t, app, step.SessionID).State == "stopped" })
	if s := sessionByID(t, app, step.SessionID); s.AgentSessionID != "" {
		t.Fatalf("session id after stop = %q, want none while the agent has not reported", s.AgentSessionID)
	}
	_, err = app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: step.SessionID})
	if err == nil || !strings.Contains(err.Error(), i18n.T("backend.space.ade.sessionIdUnknown.body", nil)) {
		t.Fatalf("take over with no id = %v, want the idUnknown refusal", err)
	}
	if err := os.WriteFile(sessions, line, 0o600); err != nil {
		t.Fatal(err)
	}
	launch, err := app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: step.SessionID})
	if err != nil {
		t.Fatalf("take over with the id reported: %v", err)
	}
	if want := fakeagent.Persona + " lean --resume " + learned.ID; sansFolderDenies(launch.Command) != want {
		t.Fatalf("take over command = %q, want %q", launch.Command, want)
	}
	if s := sessionByID(t, app, step.SessionID); s.AgentSessionID != learned.ID {
		t.Fatalf("stored session id = %q, want %q", s.AgentSessionID, learned.ID)
	}

	rec, err := app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{
		Name: "ask", Kind: scripts.KindSmart, Command: "Say hi", Color: "blue", Smart: &scripts.Smart{Model: "fast"},
	}})
	if err != nil {
		t.Fatal(err)
	}
	setProvider(t, app, fakeprovider.ID)
	args := scriptruns.RunArgs{ScriptID: rec.ID}
	pv, err := app.W.ScriptRuns.Preview(args)
	if err != nil {
		t.Fatal(err)
	}
	started, err := app.W.ScriptRuns.Start(scriptruns.StartArgs{RunArgs: args, Hash: pv.Hash})
	if err != nil {
		t.Fatal(err)
	}
	var smart scriptruns.Run
	testx.WaitUntil(t, waitFor, func() bool {
		smart, _ = app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: started.RunID})
		return smart.State == "done"
	})
	app.RestartAfter(func(db *sql.DB) {
		if _, err := db.Exec(`UPDATE script_runs SET provider = ? WHERE id = ?`, fakeprovider.LeanID, smart.ID); err != nil {
			t.Fatal(err)
		}
	})
	resume, err := app.W.ScriptRuns.ResumeCommand(scriptruns.ResumeCommandArgs{RunID: smart.ID})
	if err != nil || resume.Token == "" || resume.Command != fakeagent.Persona+" lean --resume "+smart.SessionID || strings.Contains(resume.Command, "lean-config") {
		t.Fatalf("ResumeCommand = %+v, %v, want a tokened command with no env in it", resume, err)
	}
	if err := open("continue-1", resume.Command, resume.Token); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		a := personaArgs(t, app)
		return strings.Contains(a, "--resume\n"+smart.SessionID) && strings.Contains(a, fakeprovider.LeanEnv)
	})
	err = open("continue-2", resume.Command, resume.Token)
	var ie *ipcerr.Error
	if !errors.As(err, &ie) || ie.Code != string(ipcerr.CodeConflict) || ie.Message != i18n.T("backend.core.scriptRun.expired.body", nil) {
		t.Fatalf("second open with the token = %v, want the expired conflict", err)
	}

	// Missing optional roles, headless: a smart script is blocked.
	setProvider(t, app, fakeprovider.LeanID)
	lean, err := app.W.AgentSvc.InfoFor(fakeprovider.LeanID)
	if err != nil {
		t.Fatal(err)
	}
	refusal := (&coreharness.MissingRole{Agent: lean.Label, Role: "smart scripts"}).Error()
	if pv, err := app.W.ScriptRuns.Preview(args); err != nil || pv.Blocker != refusal {
		t.Fatalf("smart Preview blocker = %q, %v, want %q", pv.Blocker, err, refusal)
	}
}

// Earlier launches keep what they got.
func TestHermeticToggleReachesEveryLaunch(t *testing.T) {
	app := wireapp.New(t, wireapp.WithProvider(testopts.ProviderFake), wireapp.WithTrackerGrace(time.Second))
	setProvider(t, app, fakeprovider.ID)
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	repoRec, err := app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: repo.Dir})
	if err != nil {
		t.Fatal(err)
	}
	rec, err := app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{
		Name: "ask", Kind: scripts.KindSmart, Command: "Say hi", Color: "blue", Smart: &scripts.Smart{Model: "deep"},
	}})
	if err != nil {
		t.Fatal(err)
	}
	for round, on := range []bool{false, true, false} {
		app.SetHermetic(t, on)
		args := scriptruns.RunArgs{ScriptID: rec.ID}
		pv, err := app.W.ScriptRuns.Preview(args)
		if err != nil {
			t.Fatalf("round %d Preview: %v", round, err)
		}
		started, err := app.W.ScriptRuns.Start(scriptruns.StartArgs{RunArgs: args, Hash: pv.Hash})
		if err != nil {
			t.Fatalf("round %d Start: %v", round, err)
		}
		testx.WaitUntil(t, waitFor, func() bool {
			r, _ := app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: started.RunID})
			return r.State == "done"
		})
		tk := task(t, app, repoRec.ID, fmt.Sprintf("flow%d", round))
		step := app.LaunchAgentOn(t, tk.ID, repoRec.ID, fmt.Sprintf("feat/h-%d", round))
		if got := strings.HasSuffix(sansFolderDenies(step.Command), " --hermetic"); got != on {
			t.Fatalf("round %d interactive command %q: hermetic flag = %v, want %v", round, step.Command, got, on)
		}
		head := fakeAgent(t, app).Headless
		if len(head) != round+1 {
			t.Fatalf("round %d: fake headless calls = %d, want %d", round, len(head), round+1)
		}
		for _, h := range head[round:] {
			if h.Hermetic != on {
				t.Fatalf("round %d headless call %+v: hermetic = %v, want %v", round, h, h.Hermetic, on)
			}
		}
	}
	head := fakeAgent(t, app).Headless
	for i, want := range []bool{false, true, false} {
		if head[i].Hermetic != want {
			t.Fatalf("headless call %d hermetic = %v, want %v", i, head[i].Hermetic, want)
		}
	}
}

var folderDenies = regexp.MustCompile(` --disallowed '(?:Bash\(git [^']*\)|(?:Edit|Write)\(//[^']*/(?:README\.md|task\.yaml|state\.yaml)\))'`)

var appConfigFlag = regexp.MustCompile(` --app-config \S+`)

// sansFolderDenies drops the flags every Space launch carries: the git and task folder denies
// and the app settings file.
func sansFolderDenies(cmd string) string {
	return appConfigFlag.ReplaceAllString(folderDenies.ReplaceAllString(cmd, ""), "")
}

// freshBranch names the branch of a new task in the repo, so a launch is the only session on it.
func freshBranch(t *testing.T, app *wireapp.App, repoID, name string) adewire.Branch {
	t.Helper()
	tk := task(t, app, repoID, name)
	br, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: branchOf(t, app, tk.ID, repoID).ID, Name: name})
	if err != nil {
		t.Fatal(err)
	}
	return br
}
