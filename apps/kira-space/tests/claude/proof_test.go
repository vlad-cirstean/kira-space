package claude

import (
	"encoding/json"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
)

// proofRun runs one agent step with prompt, which must end in finish_step, and returns the task and its
// proofs once the run is done. The agent learns the proof format from the README and the prompt text.
func proofRun(t *testing.T, prompt string) (*adeFixture, adewire.Task, []adewire.TaskProof) {
	t.Helper()
	f := newAdeFixture(t, nil)
	step := "  - id: one\n    name: one\n    kind: agent\n    runs_on: each repo\n    timeout: 4m\n    prompt: |\n      " + prompt + "\n"
	f.saveWorkflow(t, "flow", step+manualStepYAML)
	task := f.createTask(t, "flow")
	run := f.startRun(t, task, "feat/proof")
	if run.State != "done" {
		t.Fatalf("run = %+v, want done; log:\n%s", run, tail(f.runLog(t, run.ID), 1500))
	}
	res, err := f.W.AdeTask.TaskProofs(ctx, adewire.TaskArgs{TaskID: task.ID})
	if err != nil {
		t.Fatalf("TaskProofs: %v", err)
	}
	return f, task, res.Proofs
}

// TestProofMcpThroughClaude has the real claude write a validation proof as proofs/<slug>/proof.md in
// the task folder (Kira applies it on save), then checks the stored proof.
func TestProofMcpThroughClaude(t *testing.T) {
	f, _, proofs := proofRun(t, `Write a validation proof named "Claude proof" in the task folder with two steps: `+
		`first a table step (description "Two rows", columns id and label, rows 1 a and 2 b), `+
		`then a document step (description "One doc", one document with body ok true). `+
		`Then call finish_step with status done.`)
	if len(proofs) != 1 || proofs[0].Name != "Claude proof" || proofs[0].Slug != "claude-proof" {
		t.Fatalf("proofs = %+v, want one named %q in folder claude-proof", proofs, "Claude proof")
	}
	steps := proofs[0].Steps
	if len(steps) != 2 || steps[0].View != "table" || steps[0].Description != "Two rows" || steps[1].View != "document" || steps[1].Description != "One doc" {
		t.Fatalf("steps = %+v, want table then document in order", steps)
	}
	f.requireCostUnder(t)
}

// TestProofMarkdownThroughClaude has the real claude write a markdown step with a bar chart from the
// README text alone and checks the stored text.
func TestProofMarkdownThroughClaude(t *testing.T) {
	f, _, proofs := proofRun(t, `Write a validation proof named "Markdown proof" in the task folder with one step: `+
		`a markdown step with description "Errors by service" showing errors per service as a bar chart: api 3, web 5, worker 0. `+
		`Then call finish_step with status done.`)
	if len(proofs) != 1 || proofs[0].Name != "Markdown proof" || len(proofs[0].Steps) != 1 || proofs[0].Steps[0].View != "markdown" || proofs[0].Steps[0].Description != "Errors by service" {
		t.Fatalf("proofs = %+v, want one markdown step %q", proofs, "Errors by service")
	}
	step, err := f.W.Proof.Step(bridge.ProofStepArgs{SessionID: proofs[0].ProofID, Rev: proofs[0].Rev, Ordinal: proofs[0].Steps[0].Ordinal})
	if err != nil {
		t.Fatal(err)
	}
	var data struct {
		Text string `json:"text"`
	}
	if err := json.Unmarshal(step.Data, &data); err != nil {
		t.Fatal(err)
	}
	for _, want := range []string{"```mermaid", "xychart", "bar"} {
		if !strings.Contains(data.Text, want) {
			t.Fatalf("text = %q, want it to contain %q", data.Text, want)
		}
	}
	for _, v := range []string{"3", "5", "0"} {
		if !strings.Contains(data.Text, v) {
			t.Fatalf("text = %q, want the value %s", data.Text, v)
		}
	}
	f.requireCostUnder(t)
}
