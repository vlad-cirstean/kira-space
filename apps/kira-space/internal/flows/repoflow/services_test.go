package repoflow_test

import (
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/configfs"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/configsync"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/repocfg"
	"github.com/kirathecat/kira-studio/internal/flowtest"
)

// Contract repo-services: tests/ui/repo-services.spec.ts reads these.
func TestRepoServicesFile(t *testing.T) {
	app := wireapp.New(t)
	r := app.NewRepo("proj")
	r.Commit("init", map[string]string{"a.txt": "a\n"})
	rec := importVia(t, app, r.Dir)
	key := rec.RepoID
	svc := app.W.RepoConfigSvc
	mask := flowtest.Mask("hash", "baseHash", "filePath")

	saved, err := svc.SaveFile(repocfg.SaveArgs{Path: key, Text: "path: " + key + "\n"})
	if err != nil || saved.Problem != nil {
		t.Fatalf("SaveFile = %+v, %v", saved, err)
	}
	view, err := svc.File(repocfg.FileArgs{Path: key})
	if err != nil {
		t.Fatal(err)
	}
	call := func(name string, services []any) configfs.FormResult {
		t.Helper()
		args := repocfg.FormArgs{File: view.File, Text: view.Text, Edits: []configfs.Edit{{Path: []string{"services"}, Value: services}}}
		app.Contract(t, "repo-services", "args:RepoConfigService.Form#"+name, args, mask)
		res, err := svc.Form(args)
		if err != nil {
			t.Fatalf("Form %s: %v", name, err)
		}
		app.Contract(t, "repo-services", "RepoConfigService.Form#"+name, res, mask)
		return res
	}

	added := call("added", []any{
		map[string]any{"script": "Dev DB", "params": map[string]any{"port": "5432"}},
		map[string]any{"script": "Dev server"},
	})
	if added.Problem != nil || items(added.Value, "services") != 2 || field(added.Value, "services", 0, "script") != "Dev DB" || !strings.Contains(added.Text, "services:") {
		t.Fatalf("Form added = %+v, want two services in the text and model", added)
	}

	dup := call("duplicate", []any{map[string]any{"script": "Dev DB"}, map[string]any{"script": "Dev DB"}})
	if dup.Problem == nil || dup.Problem.Path != "/services/1/script" {
		t.Fatalf("Form duplicate problem = %+v, want one at /services/1/script", dup.Problem)
	}

	// A shared file with services is offered to the repository of its origin, not blocked.
	r.AddRemote("https://example.com/acme/app.git")
	shared := app.NewRepo("shared")
	shared.Commit("init", map[string]string{
		"kira-config.yaml":    "version: 1\nmodules: [repos]\n",
		"repos/acme-app.yaml": "origin: https://example.com/acme/app.git\nservices:\n  - script: Dev DB\n",
	})
	sync := app.W.ConfigSyncSvc
	if _, err := sync.SetRepo(bridge.ConfigSyncSetRepoArgs{URL: "file://" + shared.Dir, Branch: "main", WindowKey: "w1"}); err != nil {
		t.Fatalf("SetRepo: %v", err)
	}
	if _, err := sync.FetchNow(bridge.ConfigSyncFetchArgs{WindowKey: "w1"}); err != nil {
		t.Fatal(err)
	}
	preview, err := sync.Preview()
	if err != nil {
		t.Fatal(err)
	}
	var services []configsync.Row
	for _, row := range preview.Rows {
		if row.Module != "repos" {
			continue
		}
		if row.Problem != "" {
			t.Fatalf("shared file with services: %s", row.Problem)
		}
		if strings.Contains(row.ID, "services") {
			services = append(services, row)
		}
	}
	if len(services) == 0 {
		t.Fatalf("preview = %+v, want a services row", preview.Rows)
	}
}
