package claude

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

type adeFixture struct {
	*realApp
	repo   *flowharness.Repo
	repoID string
}

const (
	agentStepYAML = "  - id: one\n    name: one\n    kind: agent\n    runs_on: each repo\n    timeout: 2m\n" +
		"    prompt: This step has no work. Call state with action step.finish and args status done.\n"
	manualStepYAML = "  - id: work\n    name: Work\n    kind: manual\n    status: in-progress\n    session: true\n"
)

// allowShell lets a TUI session run shell commands unasked; the tests have no one to answer a
// permission prompt.
var allowShell = map[string]string{".claude/settings.json": `{"permissions":{"allow":["Bash"]}}` + "\n"}

var poison = map[string]string{".claude/settings.json": `{"permissions":{"deny":["mcp__kira-space__state"]}}` + "\n"}
