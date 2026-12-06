package adeflow_test

import (
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

// The per-step agent key: agent, review and manual-with-session steps take it, an unknown provider
// or a session-less manual step is refused; UI half: agent-provider.spec.ts.
func TestStepAgentKey(t *testing.T) {
	app := flowharness.New(t)
	saveWorkflow(t, app, "flow", flowYAML("flow", agentStep("pinned", "    agent: opencode\n")+agentStep("plain", "")+manualStep+"    agent: opencode\n"))
	entry, _ := workflowEntry(t, app, "flow.yaml")
	steps := entry.Workflow.Steps
	if got := steps[stepIndex(t, *entry.Workflow, "pinned")].Agent; got != "opencode" {
		t.Fatalf("pinned agent = %q, want opencode", got)
	}
	if got := steps[stepIndex(t, *entry.Workflow, "plain")].Agent; got != "" {
		t.Fatalf("plain agent = %q, want none", got)
	}
	if got := steps[stepIndex(t, *entry.Workflow, "signoff")].Agent; got != "opencode" {
		t.Fatalf("manual session agent = %q, want opencode", got)
	}

	// A save through the editor writes the key, and clearing it removes the key.
	wf := *entry.Workflow
	wf.Steps = append([]adewire.WorkflowStep(nil), wf.Steps...)
	wf.Steps[stepIndex(t, wf, "plain")].Agent = "claude"
	wf.Steps[stepIndex(t, wf, "pinned")].Agent = ""
	saveEntry(t, app, "flow.yaml", wf, entry.Hash)
	y := workflowYaml(t, app, "flow.yaml")
	mustContain(t, "saved yaml", y, "agent: claude", "agent: opencode")
	if n := strings.Count(y, "agent: opencode"); n != 1 {
		t.Fatalf("yaml holds %d opencode keys, want only the manual step's:\n%s", n, y)
	}

	bad := func(name, yaml, want string) {
		t.Helper()
		e, err := app.W.AdeTask.SaveWorkflowYaml(ctx, adewire.SaveWorkflowYamlArgs{FileName: name + ".yaml", Yaml: yaml})
		if err != nil {
			t.Fatal(err)
		}
		if e.Error == nil {
			t.Fatalf("%s saved, want it refused", name)
		}
		mustContain(t, name+" error", e.Error.Message, want)
	}
	bad("unknown", flowYAML("unknown", agentStep("one", "    agent: nope\n")), "agent")
	bad("nosession", flowYAML("nosession", "  - id: m\n    name: M\n    kind: manual\n    status: in-review\n    agent: opencode\n"), "agent")
}
