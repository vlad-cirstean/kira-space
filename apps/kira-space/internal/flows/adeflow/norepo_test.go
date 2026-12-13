package adeflow_test

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

// start a workflow without a repo. Contract ade-norepo: tests/ui/ade-v2-norepo.spec.ts reads these.

const nrScenario = "ade-norepo"

// outsideOneYML is the stage that picks repos: it runs in the task folder.
const outsideOneYML = "  - id: one\n    name: one\n    kind: agent\n    outside_repo: true\n    timeout: 1m\n    prompt: ask for branches\n"

var nrMask = flowharness.Mask("terminalId", "command", "cwd", "createdAt", "expiresAt", "startedAt", "finishedAt", "addedAt", "updatedAt",
	"lastActiveAt", "worktree")

type nrFixture struct {
	app  *flowharness.App
	api  string
	task adewire.Task
	dir  string // the task folder
}
