package adeflow_test

import (
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

// Markdown playbooks. Contract ade-playbooks: tests/ui/ade-v2-workflow-playbooks.spec.ts reads
// these.
const pbScenario = "ade-playbooks"

const pbWorkflow = "id: ship-it\nname: Ship it\nsteps:\n" +
	"  - id: build\n    name: Build\n    kind: agent\n    status: in-review\n    runs_on: each repo\n    timeout: 5m\n    prompt: Build {branch} in {repo}.\n" +
	"    results:\n      - id: done\n        ok: true\n        description: The build is green.\n      - id: failed\n        ok: false\n        description: The build fails.\n" +
	"  - step: lib-impl\n    id: lib\n    prompt_extra: Also mention the changelog.\n" +
	"  - id: check\n    name: Check\n    kind: script\n    runs_on: each repo\n    timeout: 5m\n    command: |\n      echo ```\n      make check\n" +
	"  - id: review\n    name: Review\n    kind: review\n    runs_on: each repo\n    timeout: 10m\n" +
	"  - id: talk\n    name: Talk\n    kind: manual\n    session: true\n" +
	"  - id: extras\n    name: Extras\n    kind: manual\n    skip: true\n"

const pbConverted = "# Ship it\n\n" +
	"Imported from the workflow `ship-it`. Follow the phases in order unless the work calls for another path.\n\n" +
	"## Build\n\nBuild {branch} in {repo}.\n\nDone when: The build is green.\nStatus: in-review\n\n" +
	"## Lib impl\n\nLibrary prompt.\n\nAlso mention the changelog.\n\n" +
	"## Check\n\nRun:\n\n````\necho ```\nmake check\n````\n\n" +
	"## Review\n\nReview the work so far and send findings back.\n\n" +
	"## Talk\n\nWork on this phase with the user.\n\n" +
	"## Extras\n\nAsk the user to do this phase.\n\nOptional.\n"

func playbookEntries(t *testing.T, app *flowharness.App) []adewire.PlaybookEntry {
	t.Helper()
	list, err := app.W.AdeTask.Workflows(ctx)
	if err != nil {
		t.Fatal(err)
	}
	return list.Playbooks
}

func playbookText(t *testing.T, app *flowharness.App, file string) adewire.PlaybookText {
	t.Helper()
	txt, err := app.W.AdeTask.PlaybookText(ctx, adewire.FileNameArgs{FileName: file})
	if err != nil {
		t.Fatal(err)
	}
	return txt
}

func TestPlaybookImportConvertsWorkflow(t *testing.T) {
	app := flowharness.New(t)
	svc := app.W.AdeTask
	if _, err := svc.SaveStepYaml(ctx, adewire.SaveStepYamlArgs{FileName: "lib-impl.yaml", Yaml: "id: lib-impl\nname: Lib impl\nkind: agent\nruns_on: once\ntimeout: 5m\nprompt: Library prompt.\n"}); err != nil {
		t.Fatal(err)
	}
	saveWorkflow(t, app, "ship-it", pbWorkflow)
	entry, ok := fileEntry(t, app, "ship-it.yaml")
	if !ok {
		t.Fatal("ship-it.yaml not listed")
	}

	imported, err := svc.ImportPlaybook(ctx, adewire.ImportPlaybookArgs{Path: entry.Path})
	if err != nil {
		t.Fatal(err)
	}
	if imported.FileName != "ship-it.md" || imported.Playbook == nil || imported.Playbook.Name != "Ship it" ||
		!slices.Equal(imported.Playbook.Phases, []string{"Build", "Lib impl", "Check", "Review", "Talk", "Extras"}) {
		t.Fatalf("ImportPlaybook = %+v", imported)
	}
	app.Contract(t, pbScenario, "AdeTaskService.ImportPlaybook#converted", imported)
	txt := playbookText(t, app, "ship-it.md")
	if txt.Text != pbConverted {
		t.Fatalf("converted text:\n%s\nwant:\n%s", txt.Text, pbConverted)
	}
	app.Contract(t, pbScenario, "AdeTaskService.PlaybookText#converted", txt)
	if _, ok := fileEntry(t, app, "ship-it.yaml"); !ok {
		t.Fatal("the workflow file is gone after conversion")
	}

	_, err = svc.ImportPlaybook(ctx, adewire.ImportPlaybookArgs{Path: entry.Path})
	if err == nil || !strings.Contains(err.Error(), "ship-it.md already exists") {
		t.Fatalf("second import = %v, want already exists", err)
	}
	app.Contract(t, pbScenario, "error:AdeTaskService.ImportPlaybook#exists", err.Error())
}

func TestPlaybookImportMarkdown(t *testing.T) {
	app := flowharness.New(t)
	svc := app.W.AdeTask
	src := filepath.Join(t.TempDir(), "Ship Checklist.md")
	text := "Intro without a title.\n\n```\n## not a phase\n```\n\n## Plan\n\n### a hint\n\n## Ship\n\nDone when: shipped.\n"
	if err := os.WriteFile(src, []byte(text), 0o644); err != nil {
		t.Fatal(err)
	}
	imported, err := svc.ImportPlaybook(ctx, adewire.ImportPlaybookArgs{Path: src})
	if err != nil {
		t.Fatal(err)
	}
	if imported.FileName != "ship-checklist.md" || imported.Playbook == nil || imported.Playbook.Name != "ship-checklist" ||
		!slices.Equal(imported.Playbook.Phases, []string{"Plan", "Ship"}) {
		t.Fatalf("ImportPlaybook = %+v", imported)
	}
	app.Contract(t, pbScenario, "AdeTaskService.ImportPlaybook#markdown", imported)
	if got := playbookText(t, app, "ship-checklist.md").Text; got != text {
		t.Fatalf("copied text = %q", got)
	}

	txtPath := filepath.Join(t.TempDir(), "notes.txt")
	if err := os.WriteFile(txtPath, []byte("x"), 0o644); err != nil {
		t.Fatal(err)
	}
	_, err = svc.ImportPlaybook(ctx, adewire.ImportPlaybookArgs{Path: txtPath})
	if err == nil {
		t.Fatal("a .txt import succeeded")
	}
	app.Contract(t, pbScenario, "error:AdeTaskService.ImportPlaybook#badext", err.Error())

	badPath := filepath.Join(t.TempDir(), "bad.yaml")
	if err := os.WriteFile(badPath, []byte("id: bad\nname: Bad\nsteps:\n  - id: a\n    name: A\n    kind: nonsense\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	_, err = svc.ImportPlaybook(ctx, adewire.ImportPlaybookArgs{Path: badPath})
	if err == nil || !strings.Contains(err.Error(), "fix line 6 of the workflow first") {
		t.Fatalf("bad yaml import = %v, want line 6", err)
	}
	app.Contract(t, pbScenario, "error:AdeTaskService.ImportPlaybook#badyaml", err.Error())
}

func TestPlaybookNewEditConflict(t *testing.T) {
	app := flowharness.New(t)
	svc := app.W.AdeTask
	first, err := svc.NewPlaybook(ctx, adewire.NewPlaybookArgs{Name: "Release check"})
	if err != nil || first.FileName != "release-check.md" || first.Playbook == nil || first.Playbook.Name != "Release check" {
		t.Fatalf("NewPlaybook = %+v, %v", first, err)
	}
	app.Contract(t, pbScenario, "AdeTaskService.NewPlaybook", first)
	second, err := svc.NewPlaybook(ctx, adewire.NewPlaybookArgs{Name: "Release check"})
	if err != nil || second.FileName != "release-check-2.md" {
		t.Fatalf("second NewPlaybook = %+v, %v", second, err)
	}

	txt := playbookText(t, app, "release-check.md")
	app.Contract(t, pbScenario, "AdeTaskService.PlaybookText#new", txt)
	edited := "# Release gate\n\nBefore a release.\n\n## Verify\n\nRun the tests.\n\n## Tag\n\nTag it.\n"
	saved, err := svc.SavePlaybook(ctx, adewire.SavePlaybookArgs{FileName: txt.FileName, Text: edited, BaseHash: txt.Hash})
	if err != nil {
		t.Fatal(err)
	}
	if saved.FileName != "release-check.md" || saved.Playbook == nil || saved.Playbook.ID != "release-check" ||
		saved.Playbook.Name != "Release gate" || !slices.Equal(saved.Playbook.Phases, []string{"Verify", "Tag"}) {
		t.Fatalf("SavePlaybook = %+v", saved)
	}
	app.Contract(t, pbScenario, "AdeTaskService.SavePlaybook#edited", saved)

	_, err = svc.SavePlaybook(ctx, adewire.SavePlaybookArgs{FileName: txt.FileName, Text: "# Stale\n", BaseHash: txt.Hash})
	if errCode(err) != "E_CONFLICT" {
		t.Fatalf("stale save = %v, want E_CONFLICT", err)
	}
	app.Contract(t, pbScenario, "error:AdeTaskService.SavePlaybook#conflict", err.Error())
	if got := playbookText(t, app, "release-check.md").Text; got != edited {
		t.Fatalf("a refused save changed the file: %q", got)
	}
}

func TestPlaybookListAndWatch(t *testing.T) {
	app := flowharness.New(t)
	dir := app.ConfigDir("workflows")
	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatal(err)
	}
	// Let the watcher arm on the new dir before the first external write.
	time.Sleep(300 * time.Millisecond)
	files := map[string]string{
		"flow.yaml": flowYAML("flow", manualStep),
		"alpha.md":  "# Alpha\n\n## One\n\n## Two\n",
		"same.md":   "# Same\n",
		"same.yaml": flowYAML("same", manualStep),
		"README.md": "# Readme\n",
		"bad.md":    "\xff\xfe not text\n",
	}
	mark := app.Events.Mark()
	for name, text := range files {
		if err := os.WriteFile(filepath.Join(dir, name), []byte(text), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	waitWorkflowsEvent(t, app, mark)

	list, err := app.W.AdeTask.Workflows(ctx)
	if err != nil {
		t.Fatal(err)
	}
	var pbs, wfs []string
	for _, e := range list.Playbooks {
		pbs = append(pbs, e.FileName)
	}
	for _, e := range list.Workflows {
		wfs = append(wfs, e.FileName)
	}
	if !slices.Equal(pbs, []string{"alpha.md", "bad.md", "same.md"}) || !slices.Equal(wfs, []string{"flow.yaml", "same.yaml"}) {
		t.Fatalf("playbooks %v, workflows %v", pbs, wfs)
	}
	if bad := list.Playbooks[1]; bad.Error == nil || bad.Playbook != nil {
		t.Fatalf("non-UTF-8 playbook = %+v, want an error and no playbook", bad)
	}
	app.Contract(t, pbScenario, "AdeTaskService.Workflows#playbooks", list)

	mark = app.Events.Mark()
	if err := os.WriteFile(filepath.Join(dir, "later.md"), []byte("# Later\n\n## Step\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	waitWorkflowsEvent(t, app, mark)
	if got := playbookEntries(t, app); len(got) != 4 {
		t.Fatalf("playbooks after an external write = %d, want 4", len(got))
	}
}
