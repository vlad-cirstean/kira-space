package appflow_test

import (
	"context"
	"encoding/json"
	"os"
	"os/exec"
	"path/filepath"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/prompts"
	coremodel "github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

var ctx = context.Background()

const waitFor = 20 * time.Second

func claude(app *wireapp.App, byRepo map[string][]fakeagent.Action) {
	app.Scenario(fakeagent.Scenario{Claude: byRepo})
}

func importRepo(t *testing.T, app *wireapp.App, dir string) model.CodeRepo {
	t.Helper()
	rec, err := app.W.CodeWorkspace.ImportRepo(ctx, bridge.CodeWorkspaceImportArgs{Path: dir})
	if err != nil {
		t.Fatalf("ImportRepo %s: %v", dir, err)
	}
	return rec
}

// cloneWithMain returns a clone at dir of a fresh bare remote with one commit on main.
func cloneWithMain(app *wireapp.App, dir string) (*rig.Repo, *rig.Bare) {
	name := filepath.Base(dir)
	bare := app.NewBare(name + "-remote")
	seed := app.NewRepo(name + "-seed")
	seed.Commit("base", map[string]string{"base.txt": "base\n"})
	bare.PushFrom(seed)
	return bare.Clone(dir), bare
}

func setSettings(t *testing.T, app *wireapp.App, patch model.SettingsPatch) {
	t.Helper()
	if _, err := app.W.Settings.Set(bridge.SettingsSetArgs{Patch: patch}); err != nil {
		t.Fatalf("Settings.Set: %v", err)
	}
}

func setGitPath(t *testing.T, app *wireapp.App, path string) {
	t.Helper()
	setSettings(t, app, model.SettingsPatch{Git: &model.GitPatch{GitPath: &path}})
}

func setAgentKeepAwake(t *testing.T, app *wireapp.App, on bool) {
	t.Helper()
	setSettings(t, app, model.SettingsPatch{Agent: &model.AgentPatch{KeepAwakeWithAgents: &on}})
}

func realGit(t *testing.T) string {
	t.Helper()
	p, err := exec.LookPath("git")
	if err != nil {
		t.Fatal(err)
	}
	abs, err := filepath.Abs(p)
	if err != nil {
		t.Fatal(err)
	}
	return abs
}

func createTask(t *testing.T, app *wireapp.App, title string, repoIDs ...string) adewire.Task {
	t.Helper()
	task, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: title, CodeRepoIDs: repoIDs})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	return task
}

func writeExecutable(t *testing.T, path, body string) {
	t.Helper()
	if err := os.WriteFile(path, []byte(body), 0o755); err != nil {
		t.Fatal(err)
	}
}

// defaultSizes is the product's default panel sizes in the wire copy of the type.
func defaultSizes(t *testing.T) model.PanelSizes {
	t.Helper()
	raw, err := json.Marshal(coremodel.DefaultPanelSizes())
	if err != nil {
		t.Fatal(err)
	}
	var out model.PanelSizes
	if err := json.Unmarshal(raw, &out); err != nil {
		t.Fatal(err)
	}
	return out
}

func quitPrompts(t *testing.T, app *wireapp.App) []prompts.Routed {
	t.Helper()
	list, err := app.W.PromptsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	var out []prompts.Routed
	for _, p := range list {
		if p.Kind == prompts.KindQuit {
			out = append(out, p)
		}
	}
	return out
}
