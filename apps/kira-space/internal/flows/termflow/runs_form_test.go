package termflow_test

import (
	"encoding/json"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/configfs"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/scripts"
)

const formRunYAML = `# Ship the build.
name: Ship # shown in the panel
schedule:
  enabled: false
  confirm: false
  cron: "0 9 * * *"
command: echo ship
color: blue
collection: Ops
`

const formSecret = `f0rm"s3cret-71`

// TestRunsForm: the form edits a run file as node edits keeping comments and key order; a secret
// param never enters the file.
func TestRunsForm(t *testing.T) {
	app := wireapp.New(t)
	cs := app.W.CustomScripts
	writeRun(t, app, "ship.yaml", formRunYAML)
	waitSnapshot(t, app, 0, func(s scripts.Snapshot) bool { _, ok := scriptOf(s, "ship"); return ok })
	view, err := cs.File(bridge.CustomScriptsFileArgs{File: "ship.yaml"})
	if err != nil {
		t.Fatal(err)
	}

	app.Contract(t, "runs-form", "file#read", view, runsMasks...)
	readArgs := bridge.CustomScriptsFormArgs{File: "ship.yaml", Text: view.Text, Edits: []configfs.Edit{}}
	app.Contract(t, "runs-form", "args:CustomScriptsService.Form#read", readArgs, runsMasks...)
	read, err := cs.Form(readArgs)
	if err != nil || read.Problem != nil || read.Text != formRunYAML {
		t.Fatalf("Form without edits = %+v, %v, want the text unchanged and no problem", read, err)
	}
	app.Contract(t, "runs-form", "form#read", read, runsMasks...)

	renameArgs := bridge.CustomScriptsFormArgs{File: "ship.yaml", Text: view.Text, Edits: []configfs.Edit{{Path: []string{"name"}, Value: "Release"}}}
	app.Contract(t, "runs-form", "args:CustomScriptsService.Form#rename", renameArgs, runsMasks...)
	renamed, err := cs.Form(renameArgs)
	if err != nil || renamed.Problem != nil || !strings.Contains(renamed.Text, "name: Release # shown in the panel") {
		t.Fatalf("Form of one scalar = %+v, %v", renamed, err)
	}
	app.Contract(t, "runs-form", "form#renamed", renamed, runsMasks...)

	args := bridge.CustomScriptsFormArgs{File: "ship.yaml", Text: view.Text, Edits: []configfs.Edit{
		{Path: []string{"name"}, Value: "Release"},
		{Path: []string{"schedule", "cron"}, Value: "30 8 * * 1"},
		{Path: []string{"params"}, Value: []any{map[string]any{"name": "token", "type": "text", "secret": true}}},
		{Path: []string{"color"}, Unset: true},
	}}
	app.Contract(t, "runs-form", "args:CustomScriptsService.Form#edited", args, runsMasks...)
	res, err := cs.Form(args)
	if err != nil || res.Problem != nil {
		t.Fatalf("Form = %+v, %v", res, err)
	}
	for _, want := range []string{"# Ship the build.", "# shown in the panel", "name: Release", `cron: 30 8 * * 1`, "secret: true", "collection: Ops"} {
		if !strings.Contains(res.Text, want) {
			t.Errorf("edited text lacks %q:\n%s", want, res.Text)
		}
	}
	if strings.Contains(res.Text, "color:") {
		t.Errorf("unset left color:\n%s", res.Text)
	}
	if strings.Index(res.Text, "schedule:") > strings.Index(res.Text, "command:") || strings.Index(res.Text, "command:") > strings.Index(res.Text, "collection:") {
		t.Errorf("key order changed:\n%s", res.Text)
	}
	app.Contract(t, "runs-form", "form#edited", res, runsMasks...)

	saveArgs := bridge.CustomScriptsSaveFileArgs{File: "ship.yaml", Text: renamed.Text, BaseHash: view.Hash}
	app.Contract(t, "runs-form", "args:CustomScriptsService.SaveFile", saveArgs, runsMasks...)
	if _, err := cs.SaveFile(bridge.CustomScriptsSaveFileArgs{File: "ship.yaml", Text: renamed.Text, BaseHash: "stale"}); errCode(err) != "E_CONFLICT" {
		t.Fatalf("SaveFile with a stale hash = %v, want E_CONFLICT", err)
	}
	saved, err := cs.SaveFile(bridge.CustomScriptsSaveFileArgs{File: "ship.yaml", Text: res.Text, BaseHash: view.Hash})
	if err != nil || saved.Problem != nil || saved.Text != res.Text {
		t.Fatalf("SaveFile = %+v, %v", saved, err)
	}
	snap := waitSnapshot(t, app, 0, func(s scripts.Snapshot) bool { r, _ := scriptOf(s, "ship"); return r.Name == "Release" })
	rec, _ := scriptOf(snap, "ship")
	if len(rec.Params) != 1 || rec.Params[0].Name != "token" || rec.Schedule == nil || rec.Schedule.Cron != "30 8 * * 1" {
		t.Fatalf("record after the save = %+v", rec)
	}

	withSecret, err := cs.SetSecrets(bridge.CustomScriptsSetSecretsArgs{ID: "ship", Values: map[string]*string{"token": new(formSecret)}})
	if err != nil || len(withSecret.SavedSecrets) != 1 {
		t.Fatalf("SetSecrets = %+v, %v", withSecret, err)
	}
	back, err := cs.File(bridge.CustomScriptsFileArgs{File: "ship.yaml"})
	if err != nil || back.Text != res.Text || strings.Contains(back.Text, "s3cret") || strings.Contains(back.Text, formSecret) {
		t.Fatalf("File after the save = %+v, %v", back, err)
	}
	app.Contract(t, "runs-form", "file#saved", back, runsMasks...)

	yamlSide := strings.Replace(view.Text, "name: Ship", "name: Rollout", 1)
	yamlArgs := bridge.CustomScriptsFormArgs{File: "ship.yaml", Text: yamlSide, Edits: []configfs.Edit{}}
	app.Contract(t, "runs-form", "args:CustomScriptsService.Form#yaml", yamlArgs, runsMasks...)
	changed, err := cs.Form(yamlArgs)
	if err != nil || changed.Problem != nil || changed.Text != yamlSide {
		t.Fatalf("Form of a YAML-side change = %+v, %v", changed, err)
	}
	if v, ok := formValue(t, changed.Value); !ok || v.Name != "Rollout" {
		t.Fatalf("decoded value = %#v, want name Rollout", changed.Value)
	}
	app.Contract(t, "runs-form", "form#yaml", changed, runsMasks...)

	badArgs := bridge.CustomScriptsFormArgs{File: "ship.yaml", Text: view.Text + "  broken: [\n", Edits: []configfs.Edit{}}
	app.Contract(t, "runs-form", "args:CustomScriptsService.Form#bad", badArgs, runsMasks...)
	bad, err := cs.Form(badArgs)
	if err != nil || bad.Problem == nil || bad.Problem.Line == 0 || bad.Value != nil {
		t.Fatalf("Form of bad text = %+v, %v, want a problem with a line and no value", bad, err)
	}
	app.Contract(t, "runs-form", "form#bad", bad, runsMasks...)

	mcpArgs := bridge.CustomScriptsFormArgs{File: "ship.yaml", Text: view.Text, Edits: []configfs.Edit{
		{Path: []string{"mcp", "enabled"}, Value: true},
		{Path: []string{"mcp", "run"}, Value: "allow"},
		{Path: []string{"mcp", "description"}, Value: "Ships the build."},
	}}
	app.Contract(t, "runs-form", "args:CustomScriptsService.Form#mcp", mcpArgs, runsMasks...)
	withMCP, err := cs.Form(mcpArgs)
	if err != nil || withMCP.Problem != nil {
		t.Fatalf("Form of the mcp block = %+v, %v", withMCP, err)
	}
	if v, ok := formValue(t, withMCP.Value); !ok || v.MCP == nil || !v.MCP.Enabled || v.MCP.Run != "allow" || v.MCP.Description != "Ships the build." {
		t.Fatalf("decoded mcp = %#v, want enabled allow with the description", withMCP.Value)
	}
	app.Contract(t, "runs-form", "form#mcp", withMCP, runsMasks...)

	invalidArgs := bridge.CustomScriptsFormArgs{File: "ship.yaml", Text: view.Text, Edits: []configfs.Edit{
		{Path: []string{"mcp", "enabled"}, Value: true},
		{Path: []string{"mcp", "run"}, Value: "always"},
	}}
	invalid, err := cs.Form(invalidArgs)
	if err != nil || invalid.Problem == nil || invalid.Problem.Path != "/mcp/run" {
		t.Fatalf("Form of mcp.run always = %+v, %v, want a problem at /mcp/run", invalid, err)
	}
	app.Contract(t, "runs-form", "form#mcpInvalid", invalid, runsMasks...)

	longArgs := bridge.CustomScriptsFormArgs{File: "ship.yaml", Text: view.Text, Edits: []configfs.Edit{
		{Path: []string{"mcp", "enabled"}, Value: true},
		{Path: []string{"mcp", "mode"}, Value: "long"},
	}}
	app.Contract(t, "runs-form", "args:CustomScriptsService.Form#mcpLong", longArgs, runsMasks...)
	withLong, err := cs.Form(longArgs)
	if err != nil || withLong.Problem != nil {
		t.Fatalf("Form of mcp.mode long = %+v, %v", withLong, err)
	}
	if v, ok := formValue(t, withLong.Value); !ok || v.MCP == nil || v.MCP.Mode != "long" || !strings.Contains(withLong.Text, "mode: long") {
		t.Fatalf("decoded mcp = %#v, want mode long in %q", withLong.Value, withLong.Text)
	}
	app.Contract(t, "runs-form", "form#mcpLong", withLong, runsMasks...)

	modeInvalid, err := cs.Form(bridge.CustomScriptsFormArgs{File: "ship.yaml", Text: view.Text, Edits: []configfs.Edit{
		{Path: []string{"mcp", "enabled"}, Value: true},
		{Path: []string{"mcp", "mode"}, Value: "forever"},
	}})
	if err != nil || modeInvalid.Problem == nil || modeInvalid.Problem.Path != "/mcp/mode" {
		t.Fatalf("Form of mcp.mode forever = %+v, %v, want a problem at /mcp/mode", modeInvalid, err)
	}
	app.Contract(t, "runs-form", "form#mcpModeInvalid", modeInvalid, runsMasks...)

	smartText := "name: Thinker\nkind: smart\nprompt: think\nmcp:\n  enabled: true\n"
	smart, err := cs.Form(bridge.CustomScriptsFormArgs{File: "ship.yaml", Text: smartText, Edits: []configfs.Edit{}})
	if err != nil || smart.Problem == nil || smart.Problem.Path != "/mcp/enabled" {
		t.Fatalf("Form of a smart file with mcp.enabled = %+v, %v, want a problem at /mcp/enabled", smart.Problem, err)
	}
}

// formFile is what these steps read of a form's decoded run file; the wire carries it untyped.
type formFile struct {
	Name string `json:"name"`
	MCP  *struct {
		Enabled     bool   `json:"enabled"`
		Description string `json:"description"`
		Run         string `json:"run"`
		Mode        string `json:"mode"`
	} `json:"mcp"`
}

func formValue(t *testing.T, value any) (formFile, bool) {
	t.Helper()
	var f formFile
	raw, err := json.Marshal(value)
	if err != nil {
		t.Fatal(err)
	}
	return f, value != nil && json.Unmarshal(raw, &f) == nil
}
