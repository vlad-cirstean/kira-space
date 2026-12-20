package adeflow_test

import (
	"encoding/json"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// orchestrator tasks. Contract ade-orchestrator: tests/ui/ade-v2-orchestrator.spec.ts reads these.

const orScenario = "ade-orchestrator"

var (
	orBoardMask = flowharness.Mask("id", "taskId", "runId", "branchId", "sessionId", "startedAt", "finishedAt", "exitCode",
		"createdAt", "updatedAt", "addedAt", "repliedAt", "sentAt", "attempt", "parentId", "branchIds", "fromTaskId", "codeRepoId")
	orItemMask = flowharness.Mask("createdAt", "expiresAt", "parentTaskId", "codeRepoId")
)

type orFixture struct {
	app  *flowharness.App
	api  string
	orch adewire.Task
}

// newORFixture registers api, workflows orch, flow and manual, and a parent task without repos;
// the fake agent's "tasks" key serves its steps. The task's orchestrator is its TUI launch, which
// the tests stand in for by calling SpawnTask with the orchestrator role.
func newORFixture(t *testing.T, tasks, api []fakeagent.Action, opts ...flowharness.Opt) *orFixture {
	t.Helper()
	app := flowharness.New(t, opts...)
	claude(app, map[string][]fakeagent.Action{"tasks": tasks, "api": api})
	repo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	rec := importRepo(t, app, repo.Dir)
	orch, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Ship login"})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	// The approval path is the owner's opt-in; tests of the default turn it back off.
	setAgentRules(t, app, model.AgentPatch{ConfirmTaskCreate: ptr(true)})
	return &orFixture{app: app, api: rec.ID, orch: orch}
}

type spawnOutcome struct {
	res agentmcp.CreateTaskResult
	err error
}

func createArgs(title, workflow, brief string, repos ...agentmcp.CreateTaskRepo) agentmcp.CreateTaskArgs {
	return agentmcp.CreateTaskArgs{Title: title, Workflow: workflow, Brief: brief, Repos: repos}
}

// spawn calls create_task as the parent's orchestrator and returns the pending answer.
func (f *orFixture) spawn(args agentmcp.CreateTaskArgs) <-chan spawnOutcome {
	out := make(chan spawnOutcome, 1)
	call := agentmcp.SpaceCall{TaskID: f.orch.ID, Role: agentmcp.RoleOrchestrator}
	go func() {
		res, err := f.app.W.AdeBoard.SpawnTask(ctx, call, args)
		out <- spawnOutcome{res, err}
	}()
	return out
}

func wantSpawn(t *testing.T, out <-chan spawnOutcome) agentmcp.CreateTaskResult {
	t.Helper()
	o := <-out
	if o.err != nil {
		t.Fatalf("create_task: %v", o.err)
	}
	return o.res
}

// spawnApproved creates one child through an approved request and returns its id.
func (f *orFixture) spawnApproved(t *testing.T, args agentmcp.CreateTaskArgs) string {
	t.Helper()
	out := f.spawn(args)
	answerTask(t, f.app, waitTaskItem(t, f.app), true)
	res := wantSpawn(t, out)
	if res.Outcome != "created" || res.TaskID == "" {
		t.Fatalf("create_task = %+v, want created", res)
	}
	return res.TaskID
}

func taskItems(app *flowharness.App) []approvals.Item {
	all, err := app.W.ApprovalsSvc.List()
	if err != nil {
		return nil
	}
	var out []approvals.Item
	for _, it := range all {
		if it.Kind == approvals.KindTaskCreate {
			out = append(out, it)
		}
	}
	return out
}

func waitTaskItem(t *testing.T, app *flowharness.App) approvals.Item {
	t.Helper()
	var got approvals.Item
	testx.WaitUntil(t, waitFor, func() bool {
		items := taskItems(app)
		if len(items) == 1 {
			got = items[0]
		}
		return len(items) == 1
	})
	return got
}

func answerTask(t *testing.T, app *flowharness.App, it approvals.Item, approve bool) {
	t.Helper()
	res, err := app.W.ApprovalsSvc.Answer(approvals.AnswerArgs{IDs: []string{it.ID}, Approve: approve})
	if err != nil || res[0].Error != "" {
		t.Fatalf("answer %s = %+v, %v", it.ID, res, err)
	}
}

type taskItemPayload struct {
	ParentTaskID string `json:"parentTaskId"`
	ParentTitle  string `json:"parentTitle"`
	Title        string `json:"title"`
	Workflow     string `json:"workflow"`
	Repos        []struct {
		CodeRepoID string `json:"codeRepoId"`
		Name       string `json:"name"`
		Base       string `json:"base"`
	} `json:"repos"`
	Brief string `json:"brief"`
}

func fakeFileOrEmpty(app *flowharness.App, name string) string {
	raw, err := os.ReadFile(filepath.Join(app.FakeDir, name))
	if err != nil {
		return ""
	}
	return string(raw)
}

func itemPayload(t *testing.T, it approvals.Item) taskItemPayload {
	t.Helper()
	var pl taskItemPayload
	if err := json.Unmarshal(it.Payload, &pl); err != nil {
		t.Fatalf("payload: %v", err)
	}
	return pl
}

func childrenOf(t *testing.T, app *flowharness.App, parent string) []adewire.Task {
	t.Helper()
	var out []adewire.Task
	for _, tk := range board(t, app).Tasks {
		if tk.ParentID == parent {
			out = append(out, tk)
		}
	}
	return out
}

func TestOrchestratorSpawn(t *testing.T) {
	const brief = "Wire the login form to the API.\n\nHand back the endpoint list."
	f := newORFixture(t, []fakeagent.Action{{Name: "done"}}, []fakeagent.Action{{Name: "done"}},
		flowharness.WithTaskRequestWait(3*time.Second))
	first := f.spawn(createArgs("API login", "flow", brief, agentmcp.CreateTaskRepo{Repo: "api", Base: "main"}))
	it := waitTaskItem(t, f.app)
	if it.Origin.Task != "Ship login" || it.Target.Name != "API login" || it.Operation.Class != "create" {
		t.Fatalf("item = %+v, want the parent's request for API login", it)
	}
	pl := itemPayload(t, it)
	if pl.ParentTaskID != f.orch.ID || len(pl.Repos) != 1 || pl.Repos[0].Base != "main" || pl.Repos[0].Name != "api" || pl.Brief != brief {
		t.Fatalf("payload = %+v", pl)
	}
	f.app.Contract(t, orScenario, "ApprovalsService.List#taskCreate", []approvals.Item{it}, orItemMask)

	answerTask(t, f.app, it, true)
	res := wantSpawn(t, first)
	if res.Outcome != "created" || res.TaskID == "" {
		t.Fatalf("result 1 = %+v, want created", res)
	}
	childID := res.TaskID
	denied := f.spawn(createArgs("Denied one", "flow", "never made", agentmcp.CreateTaskRepo{Repo: "api"}))
	it = waitTaskItem(t, f.app)
	b := board(t, f.app)
	child := taskOf(t, b, childID)
	if child.ParentID != f.orch.ID || child.ParentTitle != "Ship login" || child.ParentArchived || child.Kind != "task" || child.Title != "API login" {
		t.Fatalf("child = %+v, want a task under the parent", child)
	}
	if got := branchOf(t, b, childID, f.api).Base; got != "main" {
		t.Fatalf("child branch base = %q, want main", got)
	}
	hs := handovers(t, f.app, childID)
	if len(hs) != 1 || hs[0].Source != "orchestrator" || hs[0].Body != brief || hs[0].FromStepName != "Ship login" || hs[0].FromTaskID != f.orch.ID {
		t.Fatalf("child handovers = %+v, want the orchestrator's brief", hs)
	}
	f.app.Contract(t, orScenario, "AdeTaskService.Board#orchestrator", b, orBoardMask)

	// A repo without a base still carries "base": the UI schema requires the key.
	if !strings.Contains(string(it.Payload), `"base":""`) {
		t.Fatalf("payload = %s, want an empty base key", it.Payload)
	}
	f.app.Contract(t, orScenario, "ApprovalsService.List#taskCreateNoBase", []approvals.Item{it}, orItemMask)

	answerTask(t, f.app, it, false)
	if res = wantSpawn(t, denied); res.Outcome != "denied" || res.TaskID != "" {
		t.Fatalf("result 2 = %+v, want denied", res)
	}
	if n := len(childrenOf(t, f.app, f.orch.ID)); n != 1 {
		t.Fatalf("children after a denial = %d, want 1", n)
	}

	slow := f.spawn(createArgs("Slow one", "flow", "nobody answers"))
	if it := waitTaskItem(t, f.app); it.Target.Name != "Slow one" {
		t.Fatalf("item = %+v, want the slow call", it)
	}
	if res = wantSpawn(t, slow); res.Outcome != "timeout" || !strings.Contains(res.Next, "3 seconds") {
		t.Fatalf("result 3 = %+v, want timeout after 3 seconds", res)
	}
	for _, it := range taskItems(f.app) {
		if it.Target.Name == "Slow one" {
			t.Fatalf("item %+v is still open after the timeout", it)
		}
	}

	// Archiving the parent withdraws a pending call; its children stay.
	withdrawn := f.spawn(createArgs("Withdrawn one", "flow", "parent archived"))
	waitTaskItem(t, f.app)
	if err := f.app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: f.orch.ID}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return len(taskItems(f.app)) == 0 })
	if res = wantSpawn(t, withdrawn); res.Outcome != "failed" {
		t.Fatalf("withdrawn call = %+v, want failed", res)
	}
	if n := len(childrenOf(t, f.app, f.orch.ID)); n != 1 {
		t.Fatalf("children after the archive = %d, want 1", n)
	}
	archived := taskByID(t, f.app, childID)
	if !archived.ParentArchived {
		t.Fatalf("child = %+v, want its parent shown archived", archived)
	}
}

func taskByID(t *testing.T, app *flowharness.App, id string) adewire.Task {
	t.Helper()
	return taskOf(t, board(t, app), id)
}

// live starts the parent's own TUI session, whose one tool call is agent activity: state.yaml is
// written only for a task with a live agent.
func (f *orFixture) live(t *testing.T) {
	t.Helper()
	f.app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})
	if _, err := f.app.W.AdeTask.AddTaskRepo(ctx, adewire.AddTaskRepoArgs{TaskID: f.orch.ID, CodeRepoID: f.api}); err != nil {
		t.Fatal(err)
	}
	l := f.app.LaunchAgentOn(t, f.orch.ID, f.api, "feat/api-orch")
	openLaunch(t, f.app, l)
	waitSession(t, f.app, l.SessionID, "running")
}

func liveActions(t *testing.T) []fakeagent.Action {
	t.Helper()
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	return []fakeagent.Action{{
		MCP:      []fakeagent.MCPCall{stateCall("steps.set", map[string]any{"steps": []any{map[string]any{"name": "Seed"}}})},
		WaitFile: hold,
	}}
}

// The orchestrator is a TUI launch on a top-level task; a child task's launch carries the same rows
// without create_task.
func TestOrchestratorToolGrants(t *testing.T) {
	f := newORFixture(t, nil, nil)
	f.app.WindowMgr.OpenWindow(shell.WindowRecord{Key: sessionWindow})
	topTask := createTask(t, f.app, "Top", f.api)
	top := f.app.LaunchAgentOn(t, topTask.ID, f.api, "feat/api-top")
	if !strings.Contains(top.Command, "create_task") {
		t.Errorf("top-level TUI launch lacks create_task:\n%s", top.Command)
	}
	childID := f.spawnApproved(t, createArgs("Child", "manual", "brief", agentmcp.CreateTaskRepo{Repo: "api"}))
	child := f.app.LaunchAgentOn(t, childID, f.api, "feat/api-child")
	if strings.Contains(child.Command, "create_task") {
		t.Errorf("child TUI launch carries create_task:\n%s", child.Command)
	}
}

// An archived, unfinished child reports its step by name, like a live one.
func TestOrchestratorArchivedChildStepName(t *testing.T) {
	f := newORFixture(t, nil, liveActions(t))
	f.live(t)
	id := f.spawnApproved(t, createArgs("Open child", "manual", "brief"))
	call := agentmcp.SpaceCall{TaskID: id, Role: agentmcp.RoleOrchestrator}
	if _, err := f.app.W.AdeBoard.SetSteps(ctx, call, []agentmcp.StepEntry{{Name: "Ship"}}); err != nil {
		t.Fatal(err)
	}
	if _, err := f.app.W.AdeBoard.EnterStep(ctx, call, "Ship"); err != nil {
		t.Fatal(err)
	}
	stepOf := func(archived bool) func(map[string]any) bool {
		return func(d map[string]any) bool {
			kids := stateChildren(d)
			return len(kids) == 1 && kids[0]["step"] == "Ship" && kids[0]["archived"] == archived && kids[0]["done"] == false
		}
	}
	stateYAML(t, f.app, f.orch.ID, stepOf(false))
	if err := f.app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: id}); err != nil {
		t.Fatal(err)
	}
	stateYAML(t, f.app, f.orch.ID, stepOf(true))
}

// The parent's state file lists its child with the repo it was created with.
func TestOrchestratorStateListsChild(t *testing.T) {
	f := newORFixture(t, nil, liveActions(t))
	f.live(t)
	childID := f.spawnApproved(t, createArgs("API login", "flow", "wire it", agentmcp.CreateTaskRepo{Repo: "api"}))
	doc := stateYAML(t, f.app, f.orch.ID, func(d map[string]any) bool { return len(stateChildren(d)) == 1 })
	if c := stateChildren(doc)[0]; c["id"] != childID || c["title"] != "API login" {
		t.Fatalf("state.yaml children = %v, want the child %s", stateChildren(doc), childID)
	}
	if got := branchOf(t, board(t, f.app), childID, f.api); got.CodeRepoID != f.api {
		t.Fatalf("child branch = %+v, want the api repo it was created with", got)
	}
}

func TestStateYAMLSteps(t *testing.T) {
	f := newORFixture(t, nil, liveActions(t))
	f.live(t)
	text, err := f.app.W.AdeBoard.SetSteps(ctx, agentmcp.SpaceCall{TaskID: f.orch.ID, Role: agentmcp.RoleOrchestrator},
		[]agentmcp.StepEntry{{Name: "Build"}, {Name: "Review"}})
	if err != nil || text == "" {
		t.Fatalf("SetSteps = %q, %v", text, err)
	}
	doc := stateYAML(t, f.app, f.orch.ID, func(d map[string]any) bool {
		task, _ := d["task"].(map[string]any)
		return task["steps"] != nil
	})
	if got := doc["task"].(map[string]any)["steps"]; strings.TrimSpace(got.(string)) != text {
		t.Fatalf("state.yaml task.steps = %q, want %q", got, text)
	}
	if err := f.app.W.AdeBoard.SetWaiting(ctx, agentmcp.SpaceCall{TaskID: f.orch.ID, Role: agentmcp.RoleOrchestrator}, "CI on api", ""); err != nil {
		t.Fatal(err)
	}
	doc = stateYAML(t, f.app, f.orch.ID, func(d map[string]any) bool {
		task, _ := d["task"].(map[string]any)
		return task["waitingOn"] == "CI on api"
	})
	if task := doc["task"].(map[string]any); task["status"] != nil {
		t.Fatalf("state.yaml task = %v, want no status key", task)
	}
}

// One parent holds at most three create_task approvals open: a fourth call is refused with an
// agent-fixable message and never reaches the queue; answering one frees a slot.
func TestOrchestratorTaskRequestCap(t *testing.T) {
	f := newORFixture(t, nil, nil, flowharness.WithTaskRequestWait(20*time.Second))
	call := agentmcp.SpaceCall{TaskID: f.orch.ID, Role: agentmcp.RoleOrchestrator}
	spawn := func(title string) (agentmcp.CreateTaskResult, error) {
		return f.app.W.AdeBoard.SpawnTask(ctx, call, agentmcp.CreateTaskArgs{Title: title, Workflow: "flow", Brief: "do " + title})
	}
	type outcome struct {
		res agentmcp.CreateTaskResult
		err error
	}
	done := make(chan outcome, 4)
	for _, title := range []string{"one", "two", "three"} {
		go func() { r, e := spawn(title); done <- outcome{r, e} }()
	}
	testx.WaitUntil(t, waitFor, func() bool { return len(taskItems(f.app)) == 3 })

	_, err := spawn("four")
	if err == nil || !strings.Contains(err.Error(), "Wait for pending task requests") {
		t.Fatalf("fourth call = %v, want the pending-requests refusal", err)
	}
	if n := len(taskItems(f.app)); n != 3 {
		t.Fatalf("open items = %d, want 3", n)
	}

	items := taskItems(f.app)
	answerTask(t, f.app, items[0], false)
	if o := <-done; o.err != nil || o.res.Outcome != agentmcp.TaskDenied {
		t.Fatalf("answered call = %+v, %v; want denied", o.res, o.err)
	}
	go func() { r, e := spawn("five"); done <- outcome{r, e} }()
	testx.WaitUntil(t, waitFor, func() bool { return len(taskItems(f.app)) == 3 })
	for _, it := range taskItems(f.app) {
		answerTask(t, f.app, it, false)
	}
	for range 3 {
		if o := <-done; o.err != nil {
			t.Fatalf("call = %+v, %v", o.res, o.err)
		}
	}
}

// Finished children mirror into the parent's chain as read-only rows, newest first.
func TestOrchestratorChildChain(t *testing.T) {
	f := newORFixture(t, nil, nil)
	ids := [2]string{
		f.spawnApproved(t, createArgs("With notes", "flow", "brief one", agentmcp.CreateTaskRepo{Repo: "api"})),
		f.spawnApproved(t, createArgs("Without row", "manual", "brief two")),
	}
	for _, id := range ids {
		call := agentmcp.SpaceCall{TaskID: id, Role: agentmcp.RoleOrchestrator}
		b := f.app.W.AdeBoard
		if _, err := b.SetSteps(ctx, call, []agentmcp.StepEntry{{Name: "ship"}}); err != nil {
			t.Fatal(err)
		}
		if _, err := b.EnterStep(ctx, call, "ship"); err != nil {
			t.Fatal(err)
		}
		if _, err := b.FinishStep(ctx, call, agentmcp.FinishStepArgs{Outcome: "done"}); err != nil {
			t.Fatal(err)
		}
	}

	hs := handovers(t, f.app, f.orch.ID)
	var mirrors []adewire.Handover
	for _, h := range hs {
		if h.Source == "child" {
			mirrors = append(mirrors, h)
		}
	}
	if len(mirrors) != 2 {
		t.Fatalf("parent handovers = %+v, want two child rows", hs)
	}
	for i, m := range mirrors {
		want := ids[1-i]
		if m.State != "note" || m.FromTaskID != want || m.Body != "" {
			t.Fatalf("mirror %d = %+v, want an empty note of %s", i, m, want)
		}
	}
	f.app.Contract(t, orScenario, "AdeTaskService.Handovers#parent", adewire.HandoversResult{Handovers: hs}, orBoardMask)
	if err := f.app.W.AdeTask.UpdateHandover(ctx, adewire.UpdateHandoverArgs{ID: mirrors[1].ID, Body: "edited"}); errCode(err) != "E_BAD_REQUEST" {
		t.Fatalf("editing a child row: %v, want E_BAD_REQUEST", err)
	}
}

// A child going done mirrors into its parent's chain; reopening and finishing again mirrors again.
func TestOrchestratorChildDoneMirror(t *testing.T) {
	f := newORFixture(t, nil, nil)
	child := f.spawnApproved(t, createArgs("Child", "manual", "the brief"))
	b := f.app.W.AdeBoard
	call := agentmcp.SpaceCall{TaskID: child, Role: agentmcp.RoleOrchestrator}
	mirrors := func() []adewire.Handover {
		var out []adewire.Handover
		for _, h := range handovers(t, f.app, f.orch.ID) {
			if h.Source == "child" && h.FromTaskID == child {
				out = append(out, h)
			}
		}
		return out
	}

	if _, err := b.SetSteps(ctx, call, []agentmcp.StepEntry{{Name: "build"}, {Name: "ship"}}); err != nil {
		t.Fatal(err)
	}
	for _, name := range []string{"build", "ship"} {
		if _, err := b.EnterStep(ctx, call, name); err != nil {
			t.Fatal(err)
		}
		if got := len(mirrors()); got != 0 || taskByID(t, f.app, child).Done {
			t.Fatalf("before finishing %s: %d mirrors, done %v", name, got, taskByID(t, f.app, child).Done)
		}
		if _, err := b.FinishStep(ctx, call, agentmcp.FinishStepArgs{Outcome: "done"}); err != nil {
			t.Fatal(err)
		}
	}
	if got := mirrors(); len(got) != 1 || !taskByID(t, f.app, child).Done {
		t.Fatalf("after the last finish: %d mirrors, want 1 and a done child", len(got))
	}

	if _, err := b.EnterStep(ctx, call, "build"); err != nil {
		t.Fatal(err)
	}
	if taskByID(t, f.app, child).Done {
		t.Fatal("step.enter left the task done")
	}
	if _, err := b.FinishStep(ctx, call, agentmcp.FinishStepArgs{Outcome: "done"}); err != nil {
		t.Fatal(err)
	}
	if got := len(mirrors()); got != 2 {
		t.Fatalf("second finish mirrors = %d, want 2", got)
	}
}

// With the default (no approval), create_task makes the child at once and the parent's timeline
// records an auto.accept naming it.
func TestOrchestratorAutoCreate(t *testing.T) {
	f := newORFixture(t, []fakeagent.Action{{Name: "done"}}, []fakeagent.Action{{Name: "done"}})
	setAgentRules(t, f.app, model.AgentPatch{ConfirmTaskCreate: ptr(false)})
	res := wantSpawn(t, f.spawn(createArgs("API login", "flow", "Wire it.", agentmcp.CreateTaskRepo{Repo: "api"})))
	if res.Outcome != "created" || res.TaskID == "" {
		t.Fatalf("result = %+v, want created", res)
	}
	if n := len(taskItems(f.app)); n != 0 {
		t.Fatalf("%d task.create approvals, want none", n)
	}
	tl, err := f.app.W.AdeTask.Timeline(ctx, adewire.TaskArgs{TaskID: f.orch.ID})
	if err != nil {
		t.Fatal(err)
	}
	var auto []adewire.TimelineEvent
	for _, e := range tl.Events {
		if e.Kind == adewire.EventAutoAccept {
			auto = append(auto, e)
		}
	}
	if len(auto) != 1 || auto[0].Cause != adewire.CauseTaskCreate || auto[0].ChildID != res.TaskID || auto[0].Title != "API login" {
		t.Fatalf("auto.accept events = %+v, want one naming the child", auto)
	}
	f.app.Contract(t, "ade-task-auto-create", "Event#autoCreate", auto[0], flowharness.Mask("id", "taskId", "at", "childId"))
	// The cap guards the approval path only.
	for i := 0; i < 4; i++ {
		if r := wantSpawn(t, f.spawn(createArgs("More "+string(rune('A'+i)), "flow", "x"))); r.Outcome != "created" {
			t.Fatalf("create %d = %+v, want created", i, r)
		}
	}
}
