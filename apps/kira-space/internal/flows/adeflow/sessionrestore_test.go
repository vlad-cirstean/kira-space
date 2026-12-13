package adeflow_test

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/scripts"
)

// Contract session-restore: tests/ui/session-restore.spec.ts reads these.

var restoreMask = flowharness.Mask("hash", "token", "endedAt", "terminalId", "command", "engineId", "context")

type restoreFix struct {
	app      *flowharness.App
	repoID   string
	hold     string
	script   scripts.CustomScript
	runTask  string
	busyTerm string
	busy     adewire.Launch
	idle     adewire.Launch
}
