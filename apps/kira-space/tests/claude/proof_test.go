package claude

import (
	"encoding/json"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// allowDraft lets a session write files in the task folder and call state unasked.
var allowDraft = map[string]string{".claude/settings.json": `{"permissions":{"allow":["Bash","Write","Edit","mcp__kira-space__state"]}}` + "\n"}

// proofRun has an ad hoc session do prompt, which writes a proof in the task folder, and returns
// the task's proofs.
func proofRun(t *testing.T, prompt string) (*adeFixture, adewire.Task, []adewire.TaskProof) {
	t.Helper()
	f := newAdeFixture(t, allowDraft)
	task := f.createTask(t, "Real proof")
	launch, mark := f.openOrchestrator(t, task, "feat/proof")
	if err := f.W.AdeTask.Send(ctx, adewire.SendArgs{SessionID: launch.SessionID, Message: prompt + " Then reply done."}); err != nil {
		t.Fatalf("Send: %v", err)
	}
	f.waitTurns(t, mark, launch.TerminalID, 1)
	var proofs []adewire.TaskProof
	testx.WaitUntil(t, 30*time.Second, func() bool {
		res, err := f.W.AdeTask.TaskProofs(ctx, adewire.TaskArgs{TaskID: task.ID})
		if err != nil {
			t.Fatalf("TaskProofs: %v", err)
		}
		proofs = res.Proofs
		return len(proofs) > 0
	})
	return f, task, proofs
}

// TestProofMcpThroughClaude has the real claude write a validation proof in the task folder, then
// checks the stored proof.
func TestProofMcpThroughClaude(t *testing.T) {
	f, _, proofs := proofRun(t, `Write a validation proof named "Claude proof" in the task folder with two steps: `+
		`first a table step (description "Two rows", columns id and label, rows 1 a and 2 b), `+
		`then a document step (description "One doc", one document with body ok true). `)
	if len(proofs) != 1 || proofs[0].Name != "Claude proof" || proofs[0].Slug != "claude-proof" {
		t.Fatalf("proofs = %+v, want one named %q in folder claude-proof", proofs, "Claude proof")
	}
	steps := proofs[0].Steps
	if len(steps) != 2 || steps[0].View != "table" || steps[0].Description != "Two rows" || steps[1].View != "document" || steps[1].Description != "One doc" {
		t.Fatalf("steps = %+v, want table then document in order", steps)
	}
	f.requireCostUnder(t)
}

// TestProofMarkdownThroughClaude has the real claude write a markdown step with a bar chart and
// checks the stored text.
func TestProofMarkdownThroughClaude(t *testing.T) {
	f, _, proofs := proofRun(t, `Write a validation proof named "Markdown proof" in the task folder with one step: `+
		`a markdown step with description "Errors by service" showing errors per service as a bar chart: api 3, web 5, worker 0. `)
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
