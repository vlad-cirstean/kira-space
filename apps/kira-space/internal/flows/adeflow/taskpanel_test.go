package adeflow_test

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

// task panel; contract ade-task-panel: tests/ui/ade-v2-task-panel.spec.ts. Session ids show as
// <id:N> placeholders.

const (
	tpScenario = "ade-task-panel"
	tpRunbook  = "https://wiki.example/runbook"
	tpOther    = "https://wiki.example/other"
)

var tpMask = flowharness.Mask("id", "createdAt", "updatedAt", "taskId", "ref")
