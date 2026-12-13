package adeflow_test

import (
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
)

func handovers(t *testing.T, app *flowharness.App, taskID string) []adewire.Handover {
	t.Helper()
	res, err := app.W.AdeTask.Handovers(ctx, adewire.TaskArgs{TaskID: taskID})
	if err != nil {
		t.Fatal(err)
	}
	return res.Handovers
}
