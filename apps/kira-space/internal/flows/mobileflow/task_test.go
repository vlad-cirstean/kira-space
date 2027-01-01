package mobileflow_test

import (
	"context"
	"encoding/json"
	"io"
	"net"
	"net/http"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"strconv"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/testx"
)

const taskScenario = "mobile-task"

var taskMasks = flowtest.Mask("createdAt", "updatedAt", "addedAt", "startedAt", "finishedAt", "sessionId", "exitCode", "attempt", "branchIds", "since", "lastFetchAt", "lastActiveAt", "at")

// The task detail reads what the board and the sessions already carry: a user note and a live
// session. Contract mobile-task: tests/mobile/task-detail.spec.ts renders the same board and
// sessions.
func TestPhoneTaskDetail(t *testing.T) {
	f := newFixture(t)
	app := f.app
	noted, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{
		Title: "Noted task", CodeRepoIDs: []string{f.branch.CodeRepoID}, Notes: "check the cache layer",
	})
	if err != nil {
		t.Fatal(err)
	}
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
	if n := byID[noted.ID].Notes; n != "check the cache layer" {
		t.Fatalf("phone board notes = %q", n)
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
}

// A phone sets a task's status by hand with the write flag alone: a status is a label, not an
// agent command. Contract mobile-task: tests/mobile/task-status.spec.ts posts the same args.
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
	args := map[string]string{"taskId": f.task.ID, "status": "a reply"}

	setWrite(false)
	if r := p.post("/api/ade/tasks/status", args); r.Status != http.StatusForbidden || r.code(t) != "E_WRITE_OFF" {
		t.Fatalf("status without write = %d %s", r.Status, r.Body)
	}
	if got := f.taskNow(t).Status; got != "" {
		t.Fatalf("a refused change reached the board: %q", got)
	}

	setWrite(true)
	for name, body := range map[string]map[string]string{
		"long text":     {"taskId": f.task.ID, "status": "21 characters of text"},
		"missing text":  {"taskId": f.task.ID},
		"missing task":  {"status": "a reply"},
		"extra field":   {"taskId": f.task.ID, "status": "a reply", "title": "renamed"},
		"old field":     {"taskId": f.task.ID, "status": "a reply", "waitingOn": "done"},
		"line two rows": {"taskId": f.task.ID, "status": "a\nb"},
	} {
		if r := p.post("/api/ade/tasks/status", body); r.Status != http.StatusBadRequest {
			t.Fatalf("%s = %d %s, want 400", name, r.Status, r.Body)
		}
	}
	if tk := f.taskNow(t); tk.Title != "Fix login" || tk.Status != "" {
		t.Fatalf("a refused change touched the task: %+v", tk)
	}

	key := "0198a3b4-0000-7000-8000-000000000001"
	r := p.send(http.MethodPost, "/api/ade/tasks/status", args, key)
	if r.Status != http.StatusOK {
		t.Fatalf("status = %d %s", r.Status, r.Body)
	}
	if tk := f.taskNow(t); tk.Status != "a reply" {
		t.Fatalf("task status after the change = %q, want a reply", tk.Status)
	}
	app.Contract(t, taskScenario, "args:POST /api/ade/tasks/status", args)
	app.Contract(t, taskScenario, "http:POST /api/ade/tasks/status", r.raw(t))

	other := map[string]string{"taskId": f.task.ID, "status": "legal"}
	if r := p.send(http.MethodPost, "/api/ade/tasks/status", other, "0198a3b4-0000-7000-8000-000000000002"); r.Status != http.StatusOK {
		t.Fatalf("second change = %d %s", r.Status, r.Body)
	}
	replay := p.send(http.MethodPost, "/api/ade/tasks/status", args, key)
	if replay.Header.Get("Idempotent-Replay") != "true" {
		t.Fatalf("replay = %d, want the first answer again", replay.Status)
	}
	if got := f.taskNow(t).Status; got != "legal" {
		t.Fatalf("a replayed key ran again: status %q, want legal", got)
	}
	empty := map[string]string{"taskId": f.task.ID, "status": ""}
	if r := p.send(http.MethodPost, "/api/ade/tasks/status", empty, "0198a3b4-0000-7000-8000-000000000003"); r.Status != http.StatusOK {
		t.Fatalf("clearing = %d %s", r.Status, r.Body)
	}
	if got := f.taskNow(t).Status; got != "" {
		t.Fatalf("status %q after clearing, want none", got)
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

// A phone starts a task's orchestrator with the agent-input flags; the desktop window opens the
// terminal. Contract mobile-task: tests/mobile/task-start.spec.ts posts the same args.
func TestPhoneStartTask(t *testing.T) {
	f := newFixture(t)
	app := f.app
	loose, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Loose end"})
	if err != nil {
		t.Fatal(err)
	}
	p, deviceID := pairedPhone(t, f)
	args := map[string]string{"taskId": loose.ID}

	if err := app.W.Mobile.SetDevicePermissions(bridge.MobileDevicePermissionsArgs{ID: deviceID, Write: true}); err != nil {
		t.Fatal(err)
	}
	if r := p.post("/api/ade/tasks/start", args); r.Status != http.StatusForbidden || r.code(t) != "E_AGENT_INPUT_OFF/global" {
		t.Fatalf("start with agent input off = %d %s", r.Status, r.Body)
	}

	if _, err := app.W.Mobile.SetAgentInputEnabled(bridge.MobileSetAgentInputArgs{Enabled: true}); err != nil {
		t.Fatal(err)
	}
	if err := app.W.Mobile.SetDevicePermissions(bridge.MobileDevicePermissionsArgs{ID: deviceID, Write: true, AgentInput: true}); err != nil {
		t.Fatal(err)
	}
	// With every window closed the start is refused before anything is prepared, so a retry once a
	// window is open is not blocked by a leftover launch.
	for _, key := range app.WindowMgr.Keys() {
		app.WindowMgr.Vanish(t, key)
	}
	if r := p.post("/api/ade/tasks/start", args); r.Status == http.StatusOK {
		t.Fatalf("start with no window = %d %s", r.Status, r.Body)
	}
	app.OpenWindow(t)
	mark := app.Events.Mark()
	agents, _ := filepath.Glob(filepath.Join(app.FakeDir, "*.env"))
	launched := make(chan bridge.WindowOpenLaunchEvent, 1)
	go func() {
		ev := app.Events.WaitAfter(t, mark, bridge.ChannelMobileOpenLaunch, nil, waitFor)
		var open bridge.WindowOpenLaunchEvent
		ev.Decode(t, &open)
		f.openLaunch(t, open.Launch)
		if err := app.W.Mobile.LaunchOpened(bridge.MobileLaunchOpenedArgs{TerminalID: open.Launch.TerminalID}); err != nil {
			t.Errorf("LaunchOpened: %v", err)
		}
		launched <- open
	}()
	r := p.post("/api/ade/tasks/start", args)
	if r.Status != http.StatusOK {
		t.Fatalf("start = %d %s", r.Status, r.Body)
	}
	open := <-launched
	var res struct {
		SessionID string `json:"sessionId"`
	}
	r.json(t, &res)
	if res.SessionID == "" || res.SessionID != open.Launch.SessionID || open.TaskID != loose.ID || open.BranchID != "" {
		t.Fatalf("start result %+v for event %+v", res, open)
	}
	app.Contract(t, taskScenario, "args:POST /api/ade/tasks/start", args)
	app.Contract(t, taskScenario, "http:POST /api/ade/tasks/start", r.raw(t), taskMasks)
	// A phone start gets the same brief as a desktop one, from the session's own hook.
	brief := sessionStartAnswer(t, app, open.Launch.TerminalID, agents)
	for _, want := range []string{"Task: Loose end", "You are the orchestrator of this task.", "Working folder: " + open.Launch.Cwd} {
		if !strings.Contains(brief, want) {
			t.Errorf("brief of a phone start lacks %q:\n%s", want, brief)
		}
	}
	f.release(t)
}

// sessionStartAnswer posts the startup hook of the agent launched after the env records in before,
// and returns the text it is answered with.
func sessionStartAnswer(t *testing.T, app *wireapp.App, terminalID string, before []string) string {
	t.Helper()
	var sock, token string
	testx.WaitUntil(t, waitFor, func() bool {
		files, _ := filepath.Glob(filepath.Join(app.FakeDir, "*.env"))
		for _, file := range files {
			if slices.Contains(before, file) {
				continue
			}
			raw, _ := os.ReadFile(file)
			for _, line := range strings.Split(string(raw), "\n") {
				kv, err := strconv.Unquote(line)
				if err != nil {
					continue
				}
				if v, ok := strings.CutPrefix(kv, "KIRA_AGENT_HOOK_SOCKET="); ok {
					sock = v
				}
				if v, ok := strings.CutPrefix(kv, "KIRA_AGENT_HOOK_TOKEN="); ok {
					token = v
				}
			}
		}
		return sock != "" && token != ""
	})
	cl := &http.Client{Transport: &http.Transport{DialContext: func(ctx context.Context, _, _ string) (net.Conn, error) {
		return (&net.Dialer{}).DialContext(ctx, "unix", sock)
	}}}
	req, err := http.NewRequest(http.MethodPost, "http://kira/hook",
		strings.NewReader(`{"hook_event_name":"SessionStart","session_id":"s1","source":"startup"}`))
	if err != nil {
		t.Fatal(err)
	}
	req.Header.Set("Authorization", "Bearer "+token)
	req.Header.Set("X-Kira-Terminal", terminalID)
	resp, err := cl.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer resp.Body.Close()
	var out struct {
		Hook struct {
			Text string `json:"additionalContext"`
		} `json:"hookSpecificOutput"`
	}
	body, _ := io.ReadAll(resp.Body)
	if err := json.Unmarshal(body, &out); err != nil {
		t.Fatalf("SessionStart answer = %d %q: %v", resp.StatusCode, body, err)
	}
	return out.Hook.Text
}
