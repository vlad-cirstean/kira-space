package adeflow_test

import (
	"encoding/base64"
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/scriptruns"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/internal/terminal"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// autoFixture is a task on started repos api and web plus uncreated docs: two real branches and one
// draft.
type autoFixture struct {
	app            *flowharness.App
	task           string
	api, web, docs string
	apiBr, webBr   adewire.Branch
	docsBr         adewire.Branch
}

func newAutoFixture(t *testing.T, opts ...flowharness.Opt) *autoFixture {
	t.Helper()
	app := flowharness.New(t, opts...)
	f := &autoFixture{app: app}
	ids := map[string]string{}
	for _, name := range []string{"api", "web", "docs"} {
		repo, _ := cloneWithMain(app, filepath.Join(app.Work, name))
		ids[name] = importRepo(t, app, repo.Dir).ID
	}
	f.api, f.web, f.docs = ids["api"], ids["web"], ids["docs"]
	task := createTask(t, app, "Fix login", f.api, f.web)
	f.task = task.ID
	for repo, name := range map[string]string{f.api: "feat/api-login", f.web: "feat/web-login"} {
		if _, err := app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: branchOf(t, board(t, app), f.task, repo).ID, Name: name}); err != nil {
			t.Fatal(err)
		}
	}
	f.refresh(t)
	return f
}

func (f *autoFixture) refresh(t *testing.T) {
	t.Helper()
	b := board(t, f.app)
	f.apiBr, f.webBr = branchOf(t, b, f.task, f.api), branchOf(t, b, f.task, f.web)
	for _, br := range b.Branches {
		if br.TaskID == f.task && br.CodeRepoID == f.docs {
			f.docsBr = br
		}
	}
}

func (f *autoFixture) script(t *testing.T, fields scripts.CustomScriptFields) scripts.CustomScript {
	t.Helper()
	if fields.Color == "" {
		fields.Color = "blue"
	}
	rec, err := f.app.W.CustomScripts.Create(bridge.CustomScriptsCreateArgs{Fields: fields})
	if err != nil {
		t.Fatalf("create script %q: %v", fields.Name, err)
	}
	return rec
}

func (f *autoFixture) preview(t *testing.T, args scriptruns.RunArgs) scriptruns.Preview {
	t.Helper()
	pv, err := f.app.W.ScriptRuns.Preview(args)
	if err != nil {
		t.Fatalf("Preview: %v", err)
	}
	return pv
}

func terminalOutput(app *flowharness.App, window, terminalID string) string {
	var sb strings.Builder
	for _, ev := range app.Events.Since(0, appevent.ChannelTerminal) {
		e, ok := ev.Data.(terminal.Event)
		if !ok || e.TerminalID != terminalID || ev.Window != window {
			continue
		}
		raw, _ := base64.StdEncoding.DecodeString(e.Data)
		sb.Write(raw)
	}
	return sb.String()
}

func errCode(err error) string {
	var ie *ipcerr.Error
	if errors.As(err, &ie) {
		return ie.Code
	}
	return ""
}

// TestAutomationSmartRun runs a smart script on a task branch: the run binds to the task and
// branch worktree. UI half: tests/ui/ade-v2-automations.spec.ts "contract: ...".
func TestAutomationSmartRun(t *testing.T) {
	f := newAutoFixture(t)
	gate := filepath.Join(t.TempDir(), "gate")
	f.app.Scenario(fakeagent.Scenario{Claude: map[string][]fakeagent.Action{
		"*": {{Name: "done", WaitFile: gate}},
	}})
	if _, err := f.app.W.AdeTask.StartBranch(ctx, adewire.StartBranchArgs{BranchID: f.apiBr.ID}); err != nil {
		t.Fatalf("StartBranch: %v", err)
	}
	f.refresh(t)
	rec := f.script(t, scripts.CustomScriptFields{Name: "audit", Kind: scripts.KindSmart, Command: "Audit {branch} on {base} in {worktree} for {task}", UseAdeDir: true})
	args := scriptruns.RunArgs{ScriptID: rec.ID, TaskID: f.task, BranchID: f.apiBr.ID}
	pv := f.preview(t, args)
	if pv.Dir.Mode != scripts.DirModeWorktree || pv.Dir.Path != f.apiBr.Worktree || pv.Dir.Pending {
		t.Fatalf("dir = %+v, want the api worktree", pv.Dir)
	}
	f.app.Contract(t, "ade-automation", "CustomScriptsService.Create", rec)
	f.app.Contract(t, "ade-automation", "ScriptRunsService.Preview", pv, flowharness.Mask("hash"))

	started, err := f.app.W.ScriptRuns.Start(scriptruns.StartArgs{RunArgs: args, Hash: pv.Hash})
	if err != nil {
		t.Fatalf("Start: %v", err)
	}
	running := f.run(t, started.RunID, "running")
	f.app.Contract(t, "ade-automation", "ScriptRunsService.Get#running", running, flowharness.Mask("createdAt", "startedAt", "finishedAt", "hash", "sessionId", "costUsd"))
	if running.Trigger != scriptruns.TriggerADE || running.TaskID != f.task || running.BranchID != f.apiBr.ID || running.Cwd != f.apiBr.Worktree {
		t.Fatalf("run = %+v", running)
	}
	if err := os.WriteFile(gate, nil, 0o600); err != nil {
		t.Fatal(err)
	}
	done := f.run(t, started.RunID, "done")
	f.app.Contract(t, "ade-automation", "ScriptRunsService.Get#done", done, flowharness.Mask("createdAt", "startedAt", "finishedAt", "hash", "sessionId", "costUsd"))
}

func (f *autoFixture) run(t *testing.T, id, state string) scriptruns.Run {
	t.Helper()
	var r scriptruns.Run
	testx.WaitUntil(t, waitFor, func() bool {
		got, err := f.app.W.ScriptRuns.Get(scriptruns.IDArgs{ID: id})
		r = got
		return err == nil && got.State == state
	})
	return r
}
