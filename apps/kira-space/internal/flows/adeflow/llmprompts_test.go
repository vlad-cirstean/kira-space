package adeflow_test

import (
	"encoding/json"
	"testing"

	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

const finishOverride = "Call finish_step when you are done."

// The Run dialog renders its message, Kira Space note and finish suffix through Preview.
func TestRunDialogPreview(t *testing.T) {
	f := newTaskFixture(t, nil)
	finish := map[string]any{
		"implicit": true,
		"results":  []map[string]any{{"id": "done", "description": "", "ok": true}, {"id": "failed", "description": "", "ok": false}},
	}
	step := map[string]any{
		"title": "Usage alerts by email", "jiraKey": "PAY-130", "jiraURL": "https://acme.atlassian.net/browse/PAY-130",
		"repo": "{repo}", "branch": "{branch}", "worktree": "{worktree}",
		"stepNumber": 1, "stepCount": 6, "stepName": "Plan from spec",
		"stepPrompt": "Read the task spec and the Jira ticket PAY-130. Write an implementation plan per repo. Do not change code yet.",
		"message":    "", "extra": "", "finish": finish,
	}
	for _, c := range []struct {
		key  string
		id   llmprompts.ID
		vars map[string]any
	}{
		{"step", "ade.step.prompt", step},
		{"space", "headless.space.suffix", map[string]any{}},
		{"finish", "headless.finishStep.suffix", finish},
	} {
		raw, err := json.Marshal(c.vars)
		if err != nil {
			t.Fatal(err)
		}
		args := llmprompts.PreviewArgs{ID: c.id, Vars: raw}
		got, err := f.app.W.LlmPromptsSvc.Preview(args)
		if err != nil {
			t.Fatalf("Preview %s: %v", c.id, err)
		}
		if len(got.Errors) != 0 || len(got.Parts) == 0 {
			t.Fatalf("Preview %s = %+v", c.id, got)
		}
		f.app.Contract(t, "ade-run", "args:LlmPromptsService.Preview#"+c.key, args)
		f.app.Contract(t, "ade-run", "LlmPromptsService.Preview#"+c.key, got)
	}
}
