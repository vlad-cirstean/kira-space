package adeflow_test

import (
	"os"
	"path/filepath"
	"slices"
	"strings"
	"testing"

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

func playbookText(t *testing.T, app *flowharness.App, file string) adewire.PlaybookText {
	t.Helper()
	txt, err := app.W.AdeTask.PlaybookText(ctx, adewire.FileNameArgs{FileName: file})
	if err != nil {
		t.Fatal(err)
	}
	return txt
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
