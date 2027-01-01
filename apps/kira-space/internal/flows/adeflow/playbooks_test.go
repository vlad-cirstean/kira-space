package adeflow_test

import (
	"os"
	"path/filepath"
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
)

// Markdown playbooks. Contract ade-playbooks: tests/ui/ade-v2-workflow-playbooks.spec.ts reads
// these.
const pbScenario = "ade-playbooks"

func playbookText(t *testing.T, app *wireapp.App, file string) adewire.PlaybookText {
	t.Helper()
	txt, err := app.W.AdeTask.PlaybookText(ctx, adewire.FileNameArgs{FileName: file})
	if err != nil {
		t.Fatal(err)
	}
	return txt
}

func TestPlaybookImportMarkdown(t *testing.T) {
	app := wireapp.New(t)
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
}

func TestPlaybookNewEditConflict(t *testing.T) {
	app := wireapp.New(t)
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

// The list shows each playbook with its phases, a non-text file with its error, and skips
// README.md.
func TestPlaybookListing(t *testing.T) {
	app := wireapp.New(t)
	dir := app.ConfigDir("workflows")
	files := map[string][]byte{
		"alpha.md":  []byte("# Alpha\n\n## One\n\n## Two\n"),
		"bad.md":    {0xff, 0xfe, 0x00, 0x01},
		"same.md":   []byte("# Same\n"),
		"README.md": []byte("# Notes about this folder\n"),
	}
	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatal(err)
	}
	for name, body := range files {
		if err := os.WriteFile(filepath.Join(dir, name), body, 0o644); err != nil {
			t.Fatal(err)
		}
	}
	app.Restart()
	res, err := app.W.AdeTask.Workflows(ctx)
	if err != nil {
		t.Fatal(err)
	}
	var names []string
	for _, e := range res.Playbooks {
		names = append(names, e.FileName)
	}
	if !slices.Equal(names, []string{"alpha.md", "bad.md", "same.md"}) {
		t.Fatalf("playbooks = %v, want alpha, bad and same without README", names)
	}
	if res.Playbooks[0].Playbook == nil || !slices.Equal(res.Playbooks[0].Playbook.Phases, []string{"One", "Two"}) ||
		res.Playbooks[1].Error == nil || res.Playbooks[1].Playbook != nil {
		t.Fatalf("entries = %+v", res.Playbooks)
	}
	app.Contract(t, pbScenario, "AdeTaskService.Workflows#playbooks", res)
}
