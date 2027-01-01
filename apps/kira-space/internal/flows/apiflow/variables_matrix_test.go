package apiflow

import (
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/localauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// Contract api-variables-matrix, read by tests/ui/studio/api-variables-matrix.spec.ts: the
// Variables tab edits one cell, one row or one column per call (EditVariables), writing the YAML in
// place (comments stay), sealing secret values in the same call, and a send resolves what was
// written.
func TestApiVariablesMatrix(t *testing.T) {
	app := wireapp.New(t)
	srv := rig.HTTP(t)
	const sc = "api-variables-matrix"
	cfg, vs := app.W.ApiConfig, app.W.Variables
	mask := flowtest.Mask("hash", "baseHash")
	paths := flowtest.Replace(app.SpaceHome, "<home>")

	col := app.SeedCollection(t, "Orders API",
		wireapp.APIVar{Name: "base_url", Value: "https://orders.example.com"},
		wireapp.APIVar{Name: "page_size", Value: "50"})
	app.WriteEnvironmentFile(t, "staging.environment.yaml", []byte("# Staging servers.\n"+
		"name: Staging # shown in the picker\n"+
		"color: green\n"+
		"variables:\n"+
		"  - name: base_url\n"+
		"    value: https://staging.example.com\n"+
		"  - name: token\n"+
		"    value: plain-token-1\n"))
	app.WriteEnvironmentFile(t, "local.environment.yaml", []byte("name: Local\ncolor: blue\nvariables:\n  - name: base_url\n    value: http://localhost:8080\n"))
	envByName := func(name string) model.Environment {
		t.Helper()
		envs, err := app.W.Environments.List()
		if err != nil {
			t.Fatal(err)
		}
		for _, e := range envs {
			if e.Name == name {
				return e
			}
		}
		t.Fatalf("environment %q missing", name)
		return model.Environment{}
	}
	staging, local := envByName("Staging"), envByName("Local")
	fileText := func(file string) string {
		t.Helper()
		d, err := cfg.File(bridge.ApiFileArgs{File: file})
		if err != nil {
			t.Fatal(err)
		}
		return d.Text
	}
	rows := func(scope model.VariableScope, id string) map[string]model.Variable {
		t.Helper()
		list, err := vs.List(bridge.VariablesScopeArgs{Scope: scope, OwnerID: id})
		if err != nil {
			t.Fatal(err)
		}
		out := map[string]model.Variable{}
		for _, v := range list {
			out[v.Name] = v
		}
		return out
	}
	sent := func(envID, name string) string {
		t.Helper()
		args := get(srv.URL + "/echo?v={{" + name + "}}")
		args.CollectionID, args.EnvironmentID = col.ID, envID
		send(t, app, args)
		return lastRequest(srv).Query
	}
	edit := func(name string, edits ...environments.VariableEdit) {
		t.Helper()
		args := bridge.VariablesEditArgs{Edits: edits}
		app.Contract(t, sc, "args:VariablesEditService.Edit#"+name, args, mask, paths)
		mark := app.Events.Mark()
		view, err := app.W.VariablesEdit.Edit(args)
		if err != nil {
			t.Fatalf("EditVariables %s: %v", name, err)
		}
		app.Contract(t, sc, "EditVariables#"+name, view, mask, paths)
		if len(apiChanges(t, app, mark)) == 0 {
			t.Errorf("EditVariables %s emitted no kira:api:dataChanged", name)
		}
	}
	env := func(e model.Environment, op, name string) environments.VariableEdit {
		return environments.VariableEdit{Scope: "environment", OwnerID: e.ID, Op: op, Name: name}
	}

	set := env(staging, environments.OpSet, "page_size")
	set.Value = new("100")
	edit("set", set)
	text := fileText(staging.File)
	for _, want := range []string{"# Staging servers.", "# shown in the picker", "name: page_size", "value: \"100\""} {
		if !strings.Contains(text, want) {
			t.Errorf("staging file lacks %q after set:\n%s", want, text)
		}
	}
	if got := rows(model.VariableScopeEnvironment, staging.ID)["page_size"].Value; got != "100" {
		t.Errorf("page_size in staging = %q, want 100", got)
	}

	edit("unset", env(staging, environments.OpUnset, "page_size"))
	if _, ok := rows(model.VariableScopeEnvironment, staging.ID)["page_size"]; ok {
		t.Error("page_size is still a row of staging after unset")
	}
	if got := rows(model.VariableScopeCollection, col.ID)["page_size"].Value; got != "50" {
		t.Errorf("collection default page_size = %q, want 50", got)
	}

	var renames []environments.VariableEdit
	for _, o := range []environments.VariableEdit{
		{Scope: "collection", OwnerID: col.ID}, {Scope: "environment", OwnerID: staging.ID}, {Scope: "environment", OwnerID: local.ID},
	} {
		o.Op, o.Name, o.NewName = environments.OpRename, "base_url", "host"
		renames = append(renames, o)
	}
	edit("rename", renames...)
	for owner, want := range map[string]string{staging.ID: "https://staging.example.com", local.ID: "http://localhost:8080"} {
		if got := rows(model.VariableScopeEnvironment, owner)["host"].Value; got != want {
			t.Errorf("renamed row host = %q, want %q", got, want)
		}
	}
	if _, old := rows(model.VariableScopeEnvironment, staging.ID)["base_url"]; old {
		t.Error("the old name is still a row")
	}
	if !strings.Contains(fileText(col.File), "name: host") {
		t.Error("the collection file keeps the old name")
	}
	if !strings.Contains(fileText(staging.File), "# shown in the picker") {
		t.Error("rename lost a comment")
	}

	// Lock a plain row: the value is sealed and the send still resolves it.
	edit("lock", env(staging, environments.OpLock, "token"))
	text = fileText(staging.File)
	if !strings.Contains(text, "secret: ${secret:staging.token}") || strings.Contains(text, "plain-token-1") {
		t.Errorf("staging file after lock:\n%s", text)
	}
	tok := rows(model.VariableScopeEnvironment, staging.ID)["token"]
	if !tok.IsSecret || !tok.SecretSet || tok.Value != "" {
		t.Errorf("token row after lock = %+v, want a set secret with no plain value", tok)
	}
	if got := sent(staging.ID, "token"); got != "v=plain-token-1" {
		t.Errorf("send of the locked row = %q, want the sealed value", got)
	}

	setSecret := env(staging, environments.OpSet, "token")
	setSecret.SecretValue = new("sealed-token-2")
	edit("setSecret", setSecret)
	if strings.Contains(fileText(staging.File), "sealed-token-2") {
		t.Error("a secret value reached the file")
	}
	if got := sent(staging.ID, "token"); got != "v=sealed-token-2" {
		t.Errorf("send after setting the secret = %q", got)
	}

	// A plain value on a secret row is refused; so is a second lock of nothing.
	bad := env(staging, environments.OpSet, "token")
	bad.Value = new("x")
	if _, err := app.W.VariablesEdit.Edit(bridge.VariablesEditArgs{Edits: []environments.VariableEdit{bad}}); testx.AsIpcErr(t, err).Code != "E_BAD_REQUEST" {
		t.Errorf("a plain value on a secret = %v, want E_BAD_REQUEST", err)
	}

	// Duplicate: the copy has its own sealed secret of the same value.
	dup, err := app.W.Environments.Duplicate(bridge.EnvironmentsIDArgs{ID: staging.ID})
	if err != nil {
		t.Fatal(err)
	}
	copyText := fileText(dup.File)
	if strings.Contains(copyText, "${secret:staging.token}") || !strings.Contains(copyText, "${secret:staging-copy.token}") {
		t.Errorf("the copy shares the secret name:\n%s", copyText)
	}
	if got := sent(dup.ID, "token"); got != "v=sealed-token-2" {
		t.Errorf("send in the copy = %q, want the copied value", got)
	}
	copySet := env(dup, environments.OpSet, "token")
	copySet.SecretValue = new("copy-only-3")
	edit("copySecret", copySet)
	if got := sent(staging.ID, "token"); got != "v=sealed-token-2" {
		t.Errorf("the original's secret changed with the copy: %q", got)
	}
	if got := sent(dup.ID, "token"); got != "v=copy-only-3" {
		t.Errorf("send in the copy = %q", got)
	}

	unlock := env(staging, environments.OpUnlock, "token")
	if _, err := app.W.VariablesEdit.Edit(bridge.VariablesEditArgs{Edits: []environments.VariableEdit{unlock}}); testx.AsIpcErr(t, err).Code != "E_CONTRACT" {
		t.Errorf("unlock through EditVariables = %v, want E_CONTRACT", err)
	}
	unlockFile := func(args bridge.ApiUnlockArgs, step string) bridge.ApiUnlockResult {
		t.Helper()
		app.Contract(t, sc, "args:VariablesEditService.Unlock#"+step, args, mask, paths)
		res, err := app.W.VariablesEdit.Unlock(args)
		if err != nil {
			t.Fatalf("UnlockVariables %s: %v", step, err)
		}
		app.Contract(t, sc, "UnlockVariables#"+step, res, mask, paths)
		return res
	}
	stillLocked := func(what string) {
		t.Helper()
		if !strings.Contains(fileText(staging.File), "${secret:staging.token}") {
			t.Errorf("%s changed the file", what)
		}
	}
	if res := unlockFile(bridge.ApiUnlockArgs{Edits: []environments.VariableEdit{unlock}}, "unconfirmed"); res.Outcome != bridge.UnlockConfirmationRequired || res.View != nil {
		t.Errorf("unlock without confirmation = %+v, want confirmation-required", res)
	}
	stillLocked("an unconfirmed unlock")
	app.OSAuth.Script(true, localauth.Cancelled)
	if res := unlockFile(bridge.ApiUnlockArgs{Edits: []environments.VariableEdit{unlock}, Confirmed: true}, "cancelled"); res.Outcome != bridge.UnlockCancelled {
		t.Errorf("unlock with a declined prompt = %+v, want cancelled", res)
	}
	stillLocked("a declined unlock")
	if len(app.OSAuth.Prompts) != 1 {
		t.Errorf("OS prompts = %d, want 1: confirmed must not skip an available prompt", len(app.OSAuth.Prompts))
	}
	app.OSAuth.Script(false, localauth.Granted)
	unlocked := unlockFile(bridge.ApiUnlockArgs{Edits: []environments.VariableEdit{unlock}, Confirmed: true}, "unlock")
	if unlocked.Outcome != bridge.UnlockDone || unlocked.View == nil {
		t.Fatalf("confirmed unlock = %+v, want done", unlocked)
	}
	text = fileText(staging.File)
	if strings.Contains(text, "secret:") || !strings.Contains(text, "value: sealed-token-2") {
		t.Errorf("staging file after unlock:\n%s", text)
	}
	if view, err := cfg.View(); err != nil {
		t.Fatal(err)
	} else {
		for _, s := range view.Secrets {
			if s.Name == "staging.token" {
				t.Errorf("unlock left the sealed secret %+v", s)
			}
		}
	}

	// Description and sharing are file edits too.
	desc := env(staging, environments.OpDescribe, "host")
	desc.Description = new("API root")
	share := env(staging, environments.OpShare, "host")
	share.Agent = new(true)
	edit("describeShare", desc, share)
	text = fileText(staging.File)
	if !strings.Contains(text, "description: API root") || !strings.Contains(text, "agent: true") {
		t.Errorf("staging file after describe and share:\n%s", text)
	}

	// Locking a shared variable drops the sharing: a shared secret needs allowed hosts.
	edit("lockShared", env(staging, environments.OpLock, "host"))
	text = fileText(staging.File)
	if !strings.Contains(text, "secret: ${secret:staging.host}") || strings.Contains(text, "agent:") {
		t.Errorf("staging file after locking a shared variable:\n%s", text)
	}

	// Unlocking drops the sharing too: a plain shared value would reach every host.
	hostShare := env(staging, environments.OpShare, "host")
	hostShare.Agent = new(true)
	hostShare.AgentHosts = []string{"api.example.com"}
	edit("shareSecret", hostShare)
	if !strings.Contains(fileText(staging.File), "agentHosts:") {
		t.Fatalf("staging file after sharing a secret:\n%s", fileText(staging.File))
	}
	app.OSAuth.Script(false, localauth.Granted)
	if res := unlockFile(bridge.ApiUnlockArgs{Edits: []environments.VariableEdit{env(staging, environments.OpUnlock, "host")}, Confirmed: true}, "unlockShared"); res.Outcome != bridge.UnlockDone {
		t.Fatalf("unlock of a shared secret = %+v, want done", res)
	}
	text = fileText(staging.File)
	if strings.Contains(text, "agent:") || strings.Contains(text, "agentHosts:") {
		t.Errorf("staging file after unlocking a shared secret:\n%s", text)
	}
	if envs, err := app.W.Environments.AgentAccess(); err != nil {
		t.Fatal(err)
	} else {
		for _, e := range envs {
			for _, v := range e.Variables {
				if e.ID == staging.ID && v.Name == "host" {
					t.Errorf("unlocked secret is still listed for agents: %+v", v)
				}
			}
		}
	}

	broken := "name: Local\nvariables:\n  - name: a\n    value: 1\n    secret: ${secret:x}\n"
	app.WriteEnvironmentFile(t, local.File, []byte(broken))
	probe := env(local, environments.OpSet, "page_size")
	probe.Value = new("1")
	_, err = app.W.VariablesEdit.Edit(bridge.VariablesEditArgs{Edits: []environments.VariableEdit{probe}})
	if testx.AsIpcErr(t, err).Code != "E_BAD_REQUEST" || fileText(local.File) != broken {
		t.Errorf("edit on a broken file = %v, file %q", err, fileText(local.File))
	}

	dir := t.TempDir()
	imp := filepath.Join(dir, "prod.json")
	if err := os.WriteFile(imp, []byte(`{"name":"Production","values":[{"key":"host","value":"https://prod.example.com"},{"key":"token","value":"","type":"secret"},{"key":"client_secret","value":"","type":"secret"},{"key":"key","value":"k","type":"secret"}]}`), 0o600); err != nil {
		t.Fatal(err)
	}
	importArgs := bridge.CollectionsImportArgs{Paths: []string{imp}}
	app.Contract(t, sc, "args:CollectionsService.Import", importArgs, flowtest.Replace(dir, "<tmp>"))
	res, err := app.W.Collections.Import(importArgs)
	if err != nil || len(res.Files) != 1 || res.Files[0].Environment == nil {
		t.Fatalf("Import = %+v, %v", res, err)
	}
	app.Contract(t, sc, "CollectionsService.Import", res, flowtest.Replace(dir, "<tmp>"))
	if got := strings.Join(res.Files[0].Environment.SecretsUnset, ","); got != "token,client_secret" {
		t.Errorf("secretsUnset = %q, want token,client_secret", got)
	}
}
