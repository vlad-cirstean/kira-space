package adeflow_test

import (
	"encoding/base64"
	"errors"
	"path/filepath"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/scriptruns"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/internal/terminal"
)

// autoFixture is a task on started repos api and web plus uncreated docs: two real branches and one
// draft.
type autoFixture struct {
	app              *flowharness.App
	task             string
	api, web, docs   string
	apiBr, webBr     adewire.Branch
	docsBr           adewire.Branch
	gateOne, gateTwo string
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
