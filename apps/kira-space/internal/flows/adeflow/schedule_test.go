package adeflow_test

import (
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/scriptruns"
	"github.com/kirathecat/kira-studio/internal/scripts"
	"github.com/kirathecat/kira-studio/internal/scripts/scriptstest"
)

// A Monday, 30 s before 09:00 UTC.
var scheduleStart = time.Date(2030, 1, 7, 8, 59, 30, 0, time.UTC)

func errText(err error) string {
	if err == nil {
		return ""
	}
	return err.Error()
}

func TestSchedulePickerListsTasks(t *testing.T) {
	f := newAutoFixture(t)
	rec := f.script(t, scripts.CustomScriptFields{Name: "nightly", Kind: scripts.KindScript, Command: "echo hi"})

	listed := f.preview(t, scriptruns.RunArgs{ScriptID: rec.ID, ListTasks: true})
	if len(listed.Needs.Tasks) != 1 || listed.Needs.Tasks[0].ID != f.task {
		t.Fatalf("Needs.Tasks = %+v, want the one task", listed.Needs.Tasks)
	}
	f.app.Contract(t, "schedule-task-picker", "ScriptRunsService.Preview#list-tasks", listed, flowharness.Mask("hash"))

	fields := scripts.CustomScriptFields{
		Name: rec.Name, Kind: rec.Kind, Command: rec.Command, Color: rec.Color,
		Schedule: &scripts.Schedule{Cron: "0 9 * * 1-5", Timezone: "UTC", Enabled: true},
	}
	scriptstest.Update(t, f.app.W.CustomScripts, rec.ID, fields)
	args := bridge.CustomScriptsSetScheduleTargetArgs{ID: rec.ID, TaskID: listed.Needs.Tasks[0].ID}
	f.app.Contract(t, "schedule-task-picker", "args:CustomScriptsService.SetScheduleTarget#task", args)
	updated, err := f.app.W.CustomScripts.SetScheduleTarget(args)
	if err != nil {
		t.Fatal(err)
	}
	if updated.Schedule == nil || updated.Schedule.TaskID != f.task {
		t.Fatalf("stored schedule = %+v, want the task kept", updated.Schedule)
	}

	// An unsaved script has no id to preview, so the picker lists nothing.
	unsaved, err := f.app.W.ScriptRuns.Preview(scriptruns.RunArgs{ListTasks: true})
	f.app.Contract(t, "schedule-task-picker", "ScriptRunsService.Preview#unsaved", map[string]any{"error": errText(err), "tasks": unsaved.Needs.Tasks})
}
