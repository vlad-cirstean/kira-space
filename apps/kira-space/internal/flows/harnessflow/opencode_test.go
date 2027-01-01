package harnessflow_test

import (
	"context"
	"net"
	"net/http"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentctx"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

const ocSession = "ses_fake01"

func fakeRead(t *testing.T, app *wireapp.App, name string) string {
	t.Helper()
	b, _ := os.ReadFile(filepath.Join(app.FakeDir, name))
	return string(b)
}

func waitFake(t *testing.T, app *wireapp.App, name string) string {
	t.Helper()
	var s string
	testx.WaitUntil(t, waitFor, func() bool { s = fakeRead(t, app, name); return s != "" })
	return s
}

func envLines(t *testing.T, raw string) map[string]string {
	t.Helper()
	out := map[string]string{}
	for _, l := range strings.Split(raw, "\n") {
		if l == "" {
			continue
		}
		kv, err := strconv.Unquote(l)
		if err != nil {
			t.Fatalf("env record line %q: %v", l, err)
		}
		k, v, _ := strings.Cut(kv, "=")
		out[k] = v
	}
	return out
}

func openTUI(t *testing.T, app *wireapp.App, l adewire.Launch) {
	t.Helper()
	if _, err := app.W.Terminal.Open(terminal.OpenArgs{
		TerminalID: l.TerminalID, Cwd: l.Cwd, Cols: 100, Rows: 30, WindowKey: window,
		Command: l.Command, LaunchKind: terminal.LaunchKindAgent,
	}); err != nil {
		t.Fatal(err)
	}
}

func hookPost(t *testing.T, sock, token, terminalID, body string) int {
	t.Helper()
	cl := &http.Client{Transport: &http.Transport{DialContext: func(ctx context.Context, _, _ string) (net.Conn, error) {
		return (&net.Dialer{}).DialContext(ctx, "unix", sock)
	}}}
	req, err := http.NewRequest(http.MethodPost, "http://kira/hook", strings.NewReader(body))
	if err != nil {
		t.Fatal(err)
	}
	req.Header.Set("Authorization", "Bearer "+token)
	req.Header.Set("X-Kira-Terminal", terminalID)
	resp, err := cl.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	_ = resp.Body.Close()
	return resp.StatusCode
}

// With no opencode CLI installed the provider is still listed, as not found.
func TestOpenCodeNotFound(t *testing.T) {
	app := wireapp.New(t)
	list, err := app.W.AgentSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	if len(list) != 2 || list[1].ID != "opencode" || list[1].Available || !list[0].Available {
		t.Fatalf("List = %+v, want claude available and opencode not", list)
	}
	app.Contract(t, "agent", "AgentService.List#no-opencode", list)
}

// OpenCode registers beside claude, chosen per launch or default, and refuses what it cannot do.
func TestOpenCodeProvider(t *testing.T) {
	app := wireapp.New(t, wireapp.WithOpenCode(), wireapp.WithTrackerGrace(time.Second))
	app.SetHermetic(t, true) // the env-word launch is hermetic only; hermetic is off by default
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	repoRec, err := app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: repo.Dir})
	if err != nil {
		t.Fatal(err)
	}

	// (a) Both providers are listed, opencode found.
	list, err := app.W.AgentSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	if len(list) != 2 || list[0].ID != "claude" || list[1].ID != "opencode" || !list[0].Available || !list[1].Available {
		t.Fatalf("List = %+v, want claude and opencode, both available", list)
	}
	app.Contract(t, "agent", "AgentService.List", list)

	// (b) "+" picks the provider per launch.
	tk := task(t, app, repoRec.ID, "plus")
	row := branchOf(t, app, tk.ID, repoRec.ID)
	br, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: row.ID, Name: "feat/api-oc"})
	if err != nil {
		t.Fatal(err)
	}
	launch, err := app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID, Provider: "opencode"})
	if err != nil {
		t.Fatalf("StartAdHoc opencode: %v", err)
	}
	if !strings.HasPrefix(launch.Command, "/usr/bin/env ") || !strings.HasSuffix(launch.Command, " opencode") {
		t.Fatalf("command = %q, want opencode", launch.Command)
	}
	openTUI(t, app, launch)
	testx.WaitUntil(t, waitFor, func() bool { return sessionByID(t, app, launch.SessionID).State == "running" })
	if s := sessionByID(t, app, launch.SessionID); s.Provider != "opencode" || s.AgentSessionID != "" {
		t.Fatalf("session = %+v, want an opencode row with no id yet", s)
	}
	env := envLines(t, waitFake(t, app, "opencode-1.env"))
	cfg := waitFake(t, app, "opencode-1.config")
	for _, want := range []string{`"mcp"`, `"type":"remote"`, `"Authorization":"Bearer `} {
		if !strings.Contains(cfg, want) {
			t.Fatalf("OPENCODE_CONFIG file lacks %s:\n%s", want, cfg)
		}
	}
	if env["OPENCODE_CONFIG"] == "" || env["OPENCODE_CONFIG_DIR"] == "" {
		t.Fatalf("launch env = %v, want OPENCODE_CONFIG and OPENCODE_CONFIG_DIR (hooks)", env)
	}
	if hooksCfg, err := os.ReadFile(filepath.Join(env["OPENCODE_CONFIG_DIR"], "opencode.json")); err != nil || !strings.Contains(string(hooksCfg), "plugin.js") {
		t.Fatalf("config dir opencode.json = %q, %v, want the plugin", hooksCfg, err)
	}
	if content := env["OPENCODE_CONFIG_CONTENT"]; strings.Contains(content, "plugin") {
		t.Fatalf("OPENCODE_CONFIG_CONTENT = %s, want context only, no plugin", content)
	}

	// (e) The plugin's events reach the listener: a bad token is refused, session.created fills the
	// id.
	sock, token := env["KIRA_AGENT_HOOK_SOCKET"], env["KIRA_AGENT_HOOK_TOKEN"]
	body := `{"type":"session.created","sessionID":"` + ocSession + `"}`
	if code := hookPost(t, sock, "wrong", launch.TerminalID, body); code != http.StatusUnauthorized {
		t.Fatalf("hook with a bad token = %d, want 401", code)
	}
	if code := hookPost(t, sock, token, launch.TerminalID, body); code != http.StatusOK {
		t.Fatalf("hook = %d, want 200", code)
	}
	testx.WaitUntil(t, waitFor, func() bool { return sessionByID(t, app, launch.SessionID).AgentSessionID == ocSession })

	// Take over keeps the stored provider: claude is the default now, the resume is opencode's.
	if err := app.W.Terminal.Close(terminal.CloseArgs{TerminalID: launch.TerminalID}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return sessionByID(t, app, launch.SessionID).State == "stopped" })
	back, err := app.W.AdeTask.TakeOver(ctx, adewire.TakeOverArgs{SessionID: launch.SessionID})
	if err != nil || !strings.HasSuffix(back.Command, " opencode -s '"+ocSession+"'") {
		t.Fatalf("TakeOver = %+v, %v, want opencode -s %s", back, err, ocSession)
	}

	// The same call with claude runs claude.
	tk2 := task(t, app, repoRec.ID, "plus2")
	br2, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: branchOf(t, app, tk2.ID, repoRec.ID).ID, Name: "feat/api-claude"})
	if err != nil {
		t.Fatal(err)
	}
	cl, err := app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br2.ID, Provider: "claude"})
	if err != nil || !strings.HasPrefix(cl.Command, "claude") {
		t.Fatalf("StartAdHoc claude = %+v, %v, want a claude command", cl, err)
	}
	if _, err := app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br2.ID, Provider: "nope"}); err == nil {
		t.Fatal("StartAdHoc with an unknown provider succeeded")
	}

	setProvider(t, app, "opencode")
	dflt, err := app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: freshBranch(t, app, repoRec.ID, "feat/api-dflt").ID})
	if err != nil || !strings.HasSuffix(dflt.Command, " opencode") {
		t.Fatalf("StartAdHoc on the default = %+v, %v, want opencode", dflt, err)
	}
	setProvider(t, app, "claude")

	rec, err := app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{
		Name: "ask", Kind: scripts.KindSmart, Command: "Say hi", Color: "blue", Smart: &scripts.Smart{Model: "default", MaxBudgetUSD: 1},
	}})
	if err != nil {
		t.Fatal(err)
	}
	setProvider(t, app, "opencode")
	pv, err := app.W.ScriptRuns.Preview(scriptruns.RunArgs{ScriptID: rec.ID})
	if err != nil {
		t.Fatal(err)
	}
	oc, err := app.W.AgentSvc.InfoFor("opencode")
	if err != nil {
		t.Fatal(err)
	}
	if want := i18n.T("backend.core.agent.noCostCap.body", map[string]string{"agent": oc.Label}); pv.Blocker != want {
		t.Fatalf("Preview blocker = %q, %v, want %q", pv.Blocker, err, want)
	}
	// A script with no cost cap passes; Claude keeps enforcing a set cap.
	uncapped, err := app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{
		Name: "ask-free", Kind: scripts.KindSmart, Command: "Say hi", Color: "blue", Smart: &scripts.Smart{Model: "default", NoCostCap: true},
	}})
	if err != nil {
		t.Fatal(err)
	}
	if uncapped.Smart == nil || uncapped.Smart.MaxBudgetUSD != 0 || !uncapped.Smart.NoCostCap {
		t.Fatalf("saved smart = %+v, want NoCostCap with no budget", uncapped.Smart)
	}
	pv, err = app.W.ScriptRuns.Preview(scriptruns.RunArgs{ScriptID: uncapped.ID})
	if err != nil || pv.Blocker != "" {
		t.Fatalf("Preview of a no-cap script on opencode = %q, %v, want no blocker", pv.Blocker, err)
	}
	setProvider(t, app, "claude")
}

// The agent context reaches OpenCode as `instructions` in OPENCODE_CONFIG_CONTENT, interactive and
// smart scripts; the hook plugin rides OPENCODE_CONFIG_DIR.
func TestAgentContextOpenCode(t *testing.T) {
	const marker = "OPENCODE-CONTEXT-MARKER\n"
	app := wireapp.New(t, wireapp.WithOpenCode(), wireapp.WithTrackerGrace(time.Second))
	app.Scenario(fakeagent.Scenario{OpenCode: map[string][]fakeagent.Action{"*": {{Name: "done"}}}})
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	repoRec, err := app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: repo.Dir})
	if err != nil {
		t.Fatal(err)
	}
	cur, err := app.W.AgentContextSvc.Get()
	if err != nil {
		t.Fatal(err)
	}
	if _, err := app.W.AgentContextSvc.Save(agentctx.SaveArgs{Text: marker, BaseHash: cur.Hash}); err != nil {
		t.Fatalf("Save: %v", err)
	}

	tk := task(t, app, repoRec.ID, "ctx")
	br, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: branchOf(t, app, tk.ID, repoRec.ID).ID, Name: "feat/api-ctx"})
	if err != nil {
		t.Fatal(err)
	}
	launch, err := app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID, Provider: "opencode"})
	if err != nil {
		t.Fatal(err)
	}
	openTUI(t, app, launch)
	env := envLines(t, waitFake(t, app, "opencode-1.env"))
	if got := waitFake(t, app, "opencode-1.context"); got != marker {
		t.Fatalf("interactive context = %q, want %q", got, marker)
	}
	if env["OPENCODE_CONFIG_DIR"] == "" || strings.Contains(env["OPENCODE_CONFIG_CONTENT"], "plugin") {
		t.Fatalf("interactive env = %v, want hooks on OPENCODE_CONFIG_DIR and context-only OPENCODE_CONFIG_CONTENT", env)
	}

	setProvider(t, app, "opencode")
	smartRun(t, app, "ask", "default")
	if got := waitFake(t, app, "opencode-2.context"); got != marker {
		t.Fatalf("headless context = %q, want %q", got, marker)
	}
	if content := envLines(t, waitFake(t, app, "opencode-2.env"))["OPENCODE_CONFIG_CONTENT"]; !strings.Contains(content, `"instructions"`) || !strings.Contains(content, `"permission"`) {
		t.Fatalf("headless OPENCODE_CONFIG_CONTENT = %s, want instructions beside permission", content)
	}
}
