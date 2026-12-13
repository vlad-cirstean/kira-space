package adeflow_test

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

// details list; contract ade-details-list: tests/ui/ade-v2-details-list.spec.ts reads these; the
// list sorts every source by one time, which the contract masks and the spec injects.

const detailsListScenario = "ade-details-list"

var detailsListMask = flowharness.Mask("id", "proofId", "taskId", "sessionId", "runId", "branchId", "createdAt", "updatedAt", "closedAt", "linkedAt", "addedAt", "ref")
