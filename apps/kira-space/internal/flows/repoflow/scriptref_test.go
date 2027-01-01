package repoflow_test

import (
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/configfs"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/repocfg"
)

// Contract repo-script-ref: tests/ui/ade-v2-repo-script.spec.ts reads these.
func TestRepoScriptRefFile(t *testing.T) {
	app := wireapp.New(t)
	r := app.NewRepo("proj")
	r.Commit("init", map[string]string{"a.txt": "a\n"})
	rec := importVia(t, app, r.Dir)
	key := rec.RepoID
	svc := app.W.RepoConfigSvc

	saved, err := svc.SaveFile(repocfg.SaveArgs{Path: key, Text: repoText(key,
		"environments:",
		"  - name: staging",
		"    deployed_sha_run:",
		"      script: Staging sha",
		"  - name: prod",
		"    deployed_sha_script: curl -fsS https://prod.example.com/version",
		"worktree:",
		"  prepare_run:",
		"    script: Install deps",
		"    params:",
		"      mode: ci",
		"      targets: [api, web]",
	)})
	if err != nil || saved.Problem != nil {
		t.Fatalf("SaveFile = %+v, %v, want a valid file", saved, err)
	}
	// Form decodes the text; the wait on Repos first makes the store serve it.
	waitRepo(t, app, rec.ID, func(r adewire.Repo) bool { return len(r.Environments) == 2 })
	served := app.AdeRepo(t, rec.ID)
	if served.Environments[0].DeployedShaScript != "" || served.Environments[1].DeployedShaScript == "" {
		t.Fatalf("Repos environments = %+v, want one _run and one inline", served.Environments)
	}
	view, err := svc.File(repocfg.FileArgs{Path: key})
	if err != nil {
		t.Fatal(err)
	}
	read, err := svc.Form(repocfg.FormArgs{File: view.File, Text: view.Text, Edits: []configfs.Edit{}})
	if err != nil {
		t.Fatal(err)
	}
	wantPrepare := map[string]any{"script": "Install deps", "params": map[string]any{"mode": "ci", "targets": []any{"api", "web"}}}
	if got := field(read.Value, "worktree", "prepare_run"); !reflect.DeepEqual(got, wantPrepare) {
		t.Fatalf("prepare_run = %+v, want %+v", got, wantPrepare)
	}
	envs := field(read.Value, "environments")
	if items(envs) != 2 || !reflect.DeepEqual(field(envs, 0, "deployed_sha_run"), map[string]any{"script": "Staging sha"}) ||
		field(envs, 0, "deployed_sha_script") != nil || field(envs, 1, "deployed_sha_run") != nil || field(envs, 1, "deployed_sha_script") == nil {
		t.Fatalf("environments = %+v, want one _run and one inline", envs)
	}

	hash := saved.Hash
	problem := func(name, text, wantPath string) {
		t.Helper()
		got, err := svc.SaveFile(repocfg.SaveArgs{Path: key, File: saved.File, BaseHash: hash, Text: text})
		if err != nil || got.Problem == nil {
			t.Fatalf("%s: SaveFile = %+v, %v, want a problem", name, got, err)
		}
		// The store serves the file's problem; Form of the same text names where it is.
		form, err := svc.Form(repocfg.FormArgs{File: saved.File, Text: text, Edits: []configfs.Edit{}})
		if err != nil || form.Problem == nil || form.Problem.Path != wantPath {
			t.Fatalf("%s: Form = %+v, %v, want a problem at %s", name, form, err, wantPath)
		}
		waitFor(t, 10*time.Second, func() bool {
			v, err := svc.File(repocfg.FileArgs{File: saved.File})
			return err == nil && v.Problem != nil && v.Problem.Message == form.Problem.Message
		})
		hash = got.Hash
		app.Contract(t, "repo-script-ref", "RepoConfigService.File#"+name, got.Problem)
	}
	problem("prepare-both", repoText(key, "worktree:", "  prepare_script: bun install", "  prepare_run: { script: Install deps }"), "/worktree/prepare_run")
	problem("env-neither", repoText(key, "environments:", "  - name: staging"), "/environments/0")
	problem("env-both", repoText(key, "environments:", "  - name: staging", "    deployed_sha_script: echo x", "    deployed_sha_run: { script: Sha }"), "/environments/0")
	problem("script-blank", repoText(key, "worktree:", "  prepare_run: { script: '  ' }"), "/worktree/prepare_run/script")
	problem("param-name", repoText(key, "worktree:", "  prepare_run: { script: Install deps, params: { Mode: ci } }"), "/worktree/prepare_run/params/Mode")

	docs, err := os.ReadFile(filepath.Join(app.ConfigDir(repocfg.Folder), configfs.DocsFile))
	if err != nil {
		t.Fatal(err)
	}
	for _, want := range []string{"prepare_run", "deployed_sha_run"} {
		if !strings.Contains(string(docs), want) {
			t.Fatalf("AGENTS.md does not name %s", want)
		}
	}
}
