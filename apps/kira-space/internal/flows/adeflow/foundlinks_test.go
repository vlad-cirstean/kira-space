package adeflow_test

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

// links found in notes and handovers. Contract ade-found-links: tests/ui/ade-v2-found-links.spec.ts
// reads these.

const flScenario = "ade-found-links"

var flMask = flowharness.Mask("id", "createdAt", "updatedAt", "taskId", "sessionId", "handoverId")

const (
	flD0     = "https://docs.google.com/document/d/d0/edit"
	flDesign = "https://docs.google.com/document/d/f1/edit"
	flPR     = "https://forge.test/acme/api/-/merge_requests/21"
	flA      = "https://ex.test/a"
	flB      = "https://ex.test/b"
)
