package dbmcpflow

import (
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/llmprompts"
)

// Edited instructions and a tool description reach the next MCP session with no restart.
func TestEditedPromptsReachNewSession(t *testing.T) {
	f := newFixture(t)
	before, err := f.connect(t, f.token(t))
	if err != nil {
		t.Fatal(err)
	}
	defer before.Close()
	if before.InitializeResult().Instructions == "" {
		t.Fatal("default instructions are empty")
	}

	const instructions = "Use these tools only for the notes database."
	const runQuery = "Run one SQL statement."
	l, err := f.app.W.LlmPromptsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	var changes []llmprompts.Change
	for _, p := range l.Prompts {
		switch p.ID {
		case "dbmcp.instructions":
			changes = append(changes, llmprompts.Change{ID: p.ID, Text: instructions, BaseHash: p.Hash})
		case "dbmcp.tool.run_query":
			changes = append(changes, llmprompts.Change{ID: p.ID, Text: runQuery, BaseHash: p.Hash})
		}
	}
	if len(changes) != 2 {
		t.Fatalf("found %d of the 2 dbmcp prompts", len(changes))
	}
	if _, err := f.app.W.LlmPromptsSvc.Save(llmprompts.SaveArgs{Changes: changes}); err != nil {
		t.Fatalf("Save: %v", err)
	}

	after, err := f.connect(t, f.token(t))
	if err != nil {
		t.Fatal(err)
	}
	defer after.Close()
	if got := after.InitializeResult().Instructions; !strings.HasPrefix(got, instructions) {
		t.Fatalf("instructions = %q, want the edit", got)
	}
	tools, err := after.ListTools(ctx, nil)
	if err != nil {
		t.Fatal(err)
	}
	for _, tool := range tools.Tools {
		if tool.Name == "run_query" {
			if !strings.HasPrefix(tool.Description, runQuery) {
				t.Fatalf("run_query description = %q, want the edit first, then any script text", tool.Description)
			}
			return
		}
	}
	t.Fatal("run_query not listed")
}
