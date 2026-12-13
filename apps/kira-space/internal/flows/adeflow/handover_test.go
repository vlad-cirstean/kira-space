package adeflow_test

import (
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

// stage handover. Contract ade-handover: tests/ui/ade-v2-handover.spec.ts reads these.

const hoScenario = "ade-handover"

var hoMask = flowharness.Mask("id", "taskId", "runId", "branchId", "sessionId", "startedAt", "finishedAt", "exitCode",
	"createdAt", "updatedAt", "addedAt", "repliedAt", "sentAt", "attempt")

func handovers(t *testing.T, app *flowharness.App, taskID string) []adewire.Handover {
	t.Helper()
	res, err := app.W.AdeTask.Handovers(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatal(err)
	}
	return res.Handovers
}

// Two each-repo runs of one step each leave their own draft. Contract ade-handover-each-repo:
// tests/ui/ade-v2-handover.spec.ts reads these.

const hoEachScenario = "ade-handover-each-repo"

const (
	apiDraft = "API: endpoint added."
	webDraft = "WEB: form wired."
)

type hoEach struct {
	app          *flowharness.App
	task         adewire.Task
	apiBr, webBr string
}

const joined = "## api · feat/api-one\n\n" + apiDraft + "\n\n## web · feat/web-one\n\n" + webDraft
