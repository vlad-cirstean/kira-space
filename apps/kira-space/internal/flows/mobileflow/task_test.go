package mobileflow_test

import (
	"net/http"
	"reflect"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const (
	taskScenario = "mobile-task"
	checkFlow    = `id: check
name: Check
steps:
  - id: check
    name: Check
    kind: script
    runs_on: each repo
    timeout: 1m
    command: 'echo oops >&2; exit 2'
  - id: review
    name: Review
    kind: manual
    status: in-review
`
)

var taskMasks = flowharness.Mask("createdAt", "updatedAt", "addedAt", "startedAt", "finishedAt", "sessionId", "exitCode", "attempt", "branchIds", "branchId", "since", "lastFetchAt", "lastActiveAt", "at")

// The task detail reads what the board, the sessions and the run log already carry: a handover, a
// user note, a failed run with its reason and a live session. Contract mobile-task:
// tests/mobile/task-detail.spec.ts renders the same board, sessions and log.
func TestPhoneTaskDetail(t *testing.T) {
	f := newFixture(t)
	app := f.app
	notes := "start with the cart total"
	if _, err := app.W.AdeTask.SetTaskStep(ctx, adewire.SetTaskStepArgs{TaskID: f.task.ID, StepID: "one", FromStepID: "review", Notes: &notes}); err != nil {
		t.Fatal(err)
	}
	if _, err := app.W.AdeTask.SaveWorkflowYaml(ctx, adewire.SaveWorkflowYamlArgs{FileName: "check.yaml", Yaml: checkFlow}); err != nil {
		t.Fatal(err)
	}
	broken, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{
		Title: "Broken check", CodeRepoIDs: []string{f.branch.CodeRepoID}, WorkflowID: "check", Notes: "check the cache layer",
	})
	if err != nil {
		t.Fatal(err)
	}
	var brokenBranch string
	for _, br := range f.board(t).Branches {
		if br.TaskID == broken.ID {
			brokenBranch = br.ID
		}
	}
	if _, err := app.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: broken.ID, BranchNames: map[string]string{brokenBranch: "feat/broken-check"}}); err != nil {
		t.Fatal(err)
	}
	var failed adewire.Run
	testx.WaitUntil(t, waitFor, func() bool {
		for _, tk := range f.board(t).Tasks {
			for _, r := range tk.Runs {
				if tk.ID == broken.ID && r.StepID == "check" && (r.State == "failed" || r.State == "stuck") {
					failed = r
					return true
				}
			}
		}
		return false
	})
	f.startSession(t)

	p, _ := pairedPhone(t, f)
	bound := f.board(t)
	r := p.get("/api/ade/board")
	if r.Status != http.StatusOK {
		t.Fatalf("GET board = %d %s", r.Status, r.Body)
	}
	var got adewire.Board
	r.json(t, &got)
	byID := map[string]adewire.Task{}
	for _, tk := range got.Tasks {
		byID[tk.ID] = tk
	}
	if h := byID[f.task.ID].HandoverIn; h == nil || h.Body != notes {
		t.Fatalf("phone board handover = %+v, want %q", h, notes)
	}
	if n := byID[broken.ID].Notes; n != "check the cache layer" {
		t.Fatalf("phone board notes = %q", n)
	}
	if o := failed.Outcome; o == nil || o.Reason != "exited with status 2" {
		t.Fatalf("failed run outcome = %+v, want the exit reason", o)
	}
	if !reflect.DeepEqual(r.raw(t), normalize(t, bound)) {
		t.Errorf("phone board differs from the bound board")
	}
	app.Contract(t, taskScenario, "http:GET /api/ade/board#task-detail", r.raw(t), taskMasks)

	sess := p.get("/api/ade/sessions")
	if sess.Status != http.StatusOK || hasKey(sess.raw(t), "cwd") {
		t.Fatalf("GET sessions = %d %s", sess.Status, sess.Body)
	}
	app.Contract(t, taskScenario, "http:GET /api/ade/sessions#task-detail", sess.raw(t), taskMasks)

	boundLog, err := app.W.AdeTask.ReadLog(ctx, adewire.ReadLogArgs{Kind: "run", ID: failed.ID})
	if err != nil || len(boundLog.Chunks) == 0 {
		t.Fatalf("bound run log = %+v, %v", boundLog, err)
	}
	logReply := p.get("/api/ade/log?kind=run&id=" + failed.ID)
	if logReply.Status != http.StatusOK || !reflect.DeepEqual(logReply.raw(t), normalize(t, boundLog)) {
		t.Fatalf("GET log = %d %s, want the bound log", logReply.Status, logReply.Body)
	}
	app.Contract(t, taskScenario, "http:GET /api/ade/log#task-detail", logReply.raw(t), taskMasks)
}

// A phone sets a task's status by hand with the write flag alone: a status is a label, not an agent
// command. Contract mobile-task: tests/mobile/task-status.spec.ts posts the same args.
func TestPhoneTaskStatus(t *testing.T) {
	f := newFixture(t)
	app := f.app
	p, deviceID := pairedPhone(t, f)
	setWrite := func(on bool) {
		t.Helper()
		if err := app.W.Mobile.SetDevicePermissions(bridge.MobileDevicePermissionsArgs{ID: deviceID, Write: on}); err != nil {
			t.Fatal(err)
		}
	}
	args := map[string]string{"taskId": f.task.ID, "status": "reviewing", "waitingOn": "a reply"}

	setWrite(false)
	if r := p.post("/api/ade/tasks/status", args); r.Status != http.StatusForbidden || r.code(t) != "E_WRITE_OFF" {
		t.Fatalf("status without write = %d %s", r.Status, r.Body)
	}
	if got := f.taskNow(t).Status; got != "" {
		t.Fatalf("a refused status change reached the board: %q", got)
	}

	setWrite(true)
	for name, body := range map[string]map[string]string{
		"long status":    {"taskId": f.task.ID, "status": "a status over twenty runes"},
		"missing status": {"taskId": f.task.ID},
		"missing task":   {"status": "done"},
		"extra field":    {"taskId": f.task.ID, "status": "done", "title": "renamed"},
	} {
		if r := p.post("/api/ade/tasks/status", body); r.Status != http.StatusBadRequest {
			t.Fatalf("%s = %d %s, want 400", name, r.Status, r.Body)
		}
	}
	if tk := f.taskNow(t); tk.Title != "Fix login" || tk.Status != "" {
		t.Fatalf("a refused status change touched the task: %+v", tk)
	}

	key := "0198a3b4-0000-7000-8000-000000000001"
	r := p.send(http.MethodPost, "/api/ade/tasks/status", args, key)
	if r.Status != http.StatusOK {
		t.Fatalf("status = %d %s", r.Status, r.Body)
	}
	if tk := f.taskNow(t); tk.Status != "reviewing" || tk.WaitingOn != "a reply" {
		t.Fatalf("task after the change = status %q waiting on %q, want reviewing and a reply", tk.Status, tk.WaitingOn)
	}
	app.Contract(t, taskScenario, "args:POST /api/ade/tasks/status", args)
	app.Contract(t, taskScenario, "http:POST /api/ade/tasks/status", r.raw(t))

	other := map[string]string{"taskId": f.task.ID, "status": "blocked"}
	if r := p.send(http.MethodPost, "/api/ade/tasks/status", other, "0198a3b4-0000-7000-8000-000000000002"); r.Status != http.StatusOK {
		t.Fatalf("second status = %d %s", r.Status, r.Body)
	}
	replay := p.send(http.MethodPost, "/api/ade/tasks/status", args, key)
	if replay.Header.Get("Idempotent-Replay") != "true" {
		t.Fatalf("replay = %d, want the first answer again", replay.Status)
	}
	if got := f.taskNow(t).Status; got != "blocked" {
		t.Fatalf("a replayed key ran again: status %q, want blocked", got)
	}
}

// A phone marks a task done and reopens it with the write flag alone. Contract mobile-task:
// tests/mobile/task-status.spec.ts posts the same args.
func TestPhoneTaskDone(t *testing.T) {
	f := newFixture(t)
	app := f.app
	p, deviceID := pairedPhone(t, f)
	setWrite := func(on bool) {
		t.Helper()
		if err := app.W.Mobile.SetDevicePermissions(bridge.MobileDevicePermissionsArgs{ID: deviceID, Write: on}); err != nil {
			t.Fatal(err)
		}
	}
	args := map[string]any{"taskId": f.task.ID, "done": true}

	setWrite(false)
	if r := p.post("/api/ade/tasks/done", args); r.Status != http.StatusForbidden || r.code(t) != "E_WRITE_OFF" {
		t.Fatalf("done without write = %d %s", r.Status, r.Body)
	}
	if f.taskNow(t).Done {
		t.Fatal("a refused change reached the board")
	}

	setWrite(true)
	for name, body := range map[string]map[string]any{
		"missing done": {"taskId": f.task.ID},
		"missing task": {"done": true},
		"extra field":  {"taskId": f.task.ID, "done": true, "title": "renamed"},
	} {
		if r := p.post("/api/ade/tasks/done", body); r.Status != http.StatusBadRequest {
			t.Fatalf("%s = %d %s, want 400", name, r.Status, r.Body)
		}
	}

	r := p.send(http.MethodPost, "/api/ade/tasks/done", args, "0198a3b4-0000-7000-8000-000000000011")
	if r.Status != http.StatusOK || !f.taskNow(t).Done {
		t.Fatalf("done = %d %s, task done = %v", r.Status, r.Body, f.taskNow(t).Done)
	}
	app.Contract(t, taskScenario, "args:POST /api/ade/tasks/done", args)
	app.Contract(t, taskScenario, "http:POST /api/ade/tasks/done", r.raw(t))

	reopen := map[string]any{"taskId": f.task.ID, "done": false}
	if r := p.send(http.MethodPost, "/api/ade/tasks/done", reopen, "0198a3b4-0000-7000-8000-000000000012"); r.Status != http.StatusOK || f.taskNow(t).Done {
		t.Fatalf("reopen = %d %s, task done = %v", r.Status, r.Body, f.taskNow(t).Done)
	}
}
