package envflow

import (
	"context"
	"encoding/json"
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/configfs"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scriptruns"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/secrets"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/terminal"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/testx"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// Contract runs-environment: a run file binds an environment (off, active or a pinned id). A shell
// script gets every exportable variable, secrets included and masked in its output; a smart run
// gets plain values only. The preview lists the environment rows, never a secret value.
func TestRunsEnvironment(t *testing.T) {
	app := wireapp.New(t)
	srv := rig.HTTP(t)
	const sc = "runs-environment"
	const secret = "s3cr3t"
	replaceURL := flowtest.Replace(srv.URL, "<http>")
	masks := []flowtest.ContractOption{flowtest.Mask("createdAt", "updatedAt", "hash"), replaceURL}

	staging := app.SeedEnvironment(t, "Staging",
		wireapp.APIVar{Name: "base_url", Value: srv.URL + "/staging"},
		wireapp.APIVar{Name: "token", Value: secret, Secret: true},
		wireapp.APIVar{Name: "bad-name", Value: "x"},
		wireapp.APIVar{Name: "KIRA_TASK", Value: "x"})
	app.SeedEnvironment(t, "Prod", wireapp.APIVar{Name: "base_url", Value: srv.URL + "/prod"})

	create := func(fields scripts.CustomScriptFields) scripts.CustomScript {
		t.Helper()
		rec, err := app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: fields})
		if err != nil {
			t.Fatalf("create %q: %v", fields.Name, err)
		}
		return rec
	}
	preview := func(key string, rec scripts.CustomScript) scriptruns.Preview {
		t.Helper()
		pv, err := app.W.ScriptRuns.Preview(scriptruns.RunArgs{ScriptID: rec.ID})
		if err != nil {
			t.Fatalf("preview %s: %v", key, err)
		}
		app.Contract(t, sc, "ScriptRunsService.Preview#"+key, pv, masks...)
		return pv
	}
	rows := func(pv scriptruns.Preview) map[string]scriptruns.EnvVar {
		out := map[string]scriptruns.EnvVar{}
		for _, e := range pv.Env {
			out[e.Name] = e
		}
		return out
	}

	// The shell run is pinned to Staging: base_url plain, token a secret row with no value, and the
	// names a process cannot take are listed as not exported.
	shell := create(scripts.CustomScriptFields{
		Name: "env-probe", Command: `printf "%s|%s" "$base_url" "$token"`, Environment: "staging",
		Params: []scripts.Param{{Name: "note", Type: scripts.ParamText, Default: []string{"hi"}}},
		MCP:    &scripts.MCPAccess{Enabled: true, Run: scripts.MCPRunAllow, Description: "Prints its environment."},
	})
	if shell.Environment != "staging" {
		t.Fatalf("created run binds %q, want staging", shell.Environment)
	}
	pv := preview("shell", shell)
	got := rows(pv)
	if base := got["base_url"]; base.Value != srv.URL+"/staging" || base.Secret || base.FromVar != "env:Staging" {
		t.Errorf("base_url row = %+v, want the plain Staging value", base)
	}
	if tok := got["token"]; !tok.Secret || tok.Value != "" || tok.FromVar != "env:Staging" {
		t.Errorf("token row = %+v, want a secret row with no value", tok)
	}
	if len(pv.EnvSkipped) != 2 || !pv.EnvSecret {
		t.Errorf("skipped = %v secret = %v, want bad-name and KIRA_TASK skipped and a secret flagged", pv.EnvSkipped, pv.EnvSecret)
	}

	// The run sees the values; its stored output shows the secret masked.
	runID := agentRun(t, app, shell.ID)
	page, err := app.W.ScriptRuns.ReadLog(scriptruns.ReadLogArgs{ID: runID})
	if err != nil {
		t.Fatal(err)
	}
	var out strings.Builder
	for _, c := range page.Chunks {
		out.WriteString(c.Text)
	}
	if want := srv.URL + "/staging|" + secrets.Mask; !strings.Contains(out.String(), want) || strings.Contains(out.String(), secret) {
		t.Errorf("output = %q, want %q and no plaintext secret", out.String(), want)
	}
	run, err := app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: runID})
	if err != nil || strings.Contains(run.Command, secret) {
		t.Errorf("run record = %+v, %v, want a command without the secret", run, err)
	}

	// A terminal launch with no planned run still reads the binding: secret reaches the process.
	reachedDir := t.TempDir()
	reached := filepath.Join(reachedDir, "reached")
	tty := create(scripts.CustomScriptFields{
		Name: "env-terminal", Environment: "staging", Command: `printf "%s|%s" "$base_url" "$token" > ` + reached,
	})
	if _, err := app.W.Terminal.Open(terminal.OpenArgs{
		TerminalID: "t-env", WindowKey: "w-env", Cols: 80, Rows: 24, LaunchKind: terminal.LaunchKindScript, ScriptID: tty.ID,
	}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, 30*time.Second, func() bool {
		raw, err := os.ReadFile(reached)
		return err == nil && string(raw) == srv.URL+"/staging|"+secret
	})

	// A smart run gets plain values only: the secret is listed as not passed.
	smart := create(scripts.CustomScriptFields{
		Name: "env-smart", Kind: scripts.KindSmart, Command: "Report the build", Environment: "staging",
		Smart: &scripts.Smart{Model: "sonnet"},
	})
	spv := preview("smart", smart)
	srows := rows(spv)
	if _, ok := srows["token"]; ok || srows["base_url"].Value != srv.URL+"/staging" {
		t.Errorf("smart env rows = %+v, want base_url and no token", srows)
	}
	if !spv.EnvSecret || !slices.Contains(spv.EnvSkipped, "token") {
		t.Errorf("smart skipped = %v secret = %v, want token withheld", spv.EnvSkipped, spv.EnvSecret)
	}

	// Active follows the picker; off reads none; an unknown pin blocks the run.
	active := create(scripts.CustomScriptFields{Name: "env-active", Command: "true", Environment: "active"})
	if pv := preview("active-none", active); len(pv.Env) != 0 {
		t.Errorf("no environment active: rows = %+v, want none", pv.Env)
	}
	if err := app.W.Environments.SetActive(bridge.EnvironmentsIDArgs{ID: staging.ID}); err != nil {
		t.Fatal(err)
	}
	if pv := preview("active-staging", active); rows(pv)["base_url"].FromVar != "env:Staging" {
		t.Errorf("Staging active: rows = %+v, want Staging rows", pv.Env)
	}
	off := create(scripts.CustomScriptFields{Name: "env-off", Command: "true"})
	if pv := preview("off", off); len(pv.Env) != 0 || off.Environment != scripts.EnvOff {
		t.Errorf("off run: rows = %+v binding %q, want none", pv.Env, off.Environment)
	}
	// The form binds a run: one node edit on environment, the picker sends the pinned id.
	view, err := app.W.CustomScripts.File(bridge.CustomScriptsFileArgs{File: off.ID + ".yaml"})
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, sc, "CustomScriptsService.File#off", view, masks...)
	read, err := app.W.CustomScripts.Form(bridge.CustomScriptsFormArgs{File: off.ID + ".yaml", Text: view.Text, Edits: []configfs.Edit{}})
	if err != nil || read.Problem != nil {
		t.Fatalf("Form read = %+v, %v", read, err)
	}
	app.Contract(t, sc, "CustomScriptsService.Form#read", read, masks...)
	bind := bridge.CustomScriptsFormArgs{File: off.ID + ".yaml", Text: view.Text, Edits: []configfs.Edit{{Path: []string{"environment"}, Value: "staging"}}}
	app.Contract(t, sc, "args:CustomScriptsService.Form#bind", bind, masks...)
	bound, err := app.W.CustomScripts.Form(bind)
	if err != nil || bound.Problem != nil || !strings.Contains(bound.Text, "environment: staging") {
		t.Fatalf("Form bind = %+v, %v, want environment: staging in the text", bound, err)
	}
	app.Contract(t, sc, "CustomScriptsService.Form#bind", bound, masks...)
	envs, err := app.W.Environments.List()
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, sc, "EnvironmentsService.List", envs, masks...)

	ghost := create(scripts.CustomScriptFields{Name: "env-ghost", Command: "true", Environment: "ghost",
		Params: []scripts.Param{{Name: "note", Type: scripts.ParamText, Default: []string{"hi"}}}})
	if pv := preview("unknown", ghost); !strings.Contains(pv.Blocker, "ghost") {
		t.Errorf("unknown pin blocker = %q, want it to name the environment", pv.Blocker)
	}
	if _, err := app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: scripts.CustomScriptFields{Name: "bad", Command: "true", Environment: "Not A Stem"}}); err == nil {
		t.Errorf("a binding that is not off, active or an id was accepted")
	}
	snap, err := app.W.CustomScripts.List()
	if err != nil {
		t.Fatal(err)
	}
	app.Contract(t, sc, "CustomScriptsService.List", snap, append(masks, flowtest.Replace(reachedDir, "<tmp>"))...)
}

// agentRun starts the script as an agent does, approves the run the secret environment asks for and
// waits for its end.
func agentRun(t *testing.T, app *wireapp.App, scriptID string) string {
	t.Helper()
	grant, err := app.Test.DbMcpGrant(t.Context(), testseam.DbMcpGrantArgs{SessionID: "env-probe"})
	if err != nil {
		t.Fatal(err)
	}
	tools := app.DbTools(grant)
	ctx, cancel := context.WithTimeout(t.Context(), time.Minute)
	defer cancel()
	var res *mcp.CallToolResult
	done := make(chan error, 1)
	go func() {
		var err error
		res, err = tools.CallTool(ctx, &mcp.CallToolParams{Name: "run_script", Arguments: map[string]any{"scriptId": scriptID}})
		done <- err
	}()
	var items []approvals.Item
	testx.WaitUntil(t, 30*time.Second, func() bool {
		items, err = app.W.ApprovalsSvc.List()
		if err != nil {
			t.Fatal(err)
		}
		return len(items) == 1
	})
	if items[0].Kind != approvals.KindScriptRun {
		t.Fatalf("approval = %+v, want a script run", items[0])
	}
	if _, err := app.W.ApprovalsSvc.Answer(approvals.AnswerArgs{IDs: []string{items[0].ID}, Approve: true}); err != nil {
		t.Fatal(err)
	}
	if err := <-done; err != nil {
		t.Fatalf("start: %v", err)
	}
	if res.IsError || len(res.Content) == 0 {
		t.Fatalf("run_script = %+v", res)
	}
	var out struct {
		RunID string `json:"runId"`
	}
	text, ok := res.Content[0].(*mcp.TextContent)
	if !ok || json.Unmarshal([]byte(text.Text), &out) != nil || out.RunID == "" {
		t.Fatalf("start: no run id in %+v", res.Content[0])
	}
	testx.WaitUntil(t, 30*time.Second, func() bool {
		run, err := app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: out.RunID})
		if err != nil {
			t.Fatal(err)
		}
		return run.State != scriptruns.StateRunning && run.State != scriptruns.StateWaiting
	})
	return out.RunID
}
