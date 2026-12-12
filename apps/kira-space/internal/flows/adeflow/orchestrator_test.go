package adeflow_test

import (
	"encoding/json"
	"fmt"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// orchestrator tasks. Contract ade-orchestrator: tests/ui/ade-v2-orchestrator.spec.ts reads these.

const orScenario = "ade-orchestrator"

var (
	orBoardMask = flowharness.Mask("id", "taskId", "runId", "branchId", "sessionId", "startedAt", "finishedAt", "exitCode",
		"createdAt", "updatedAt", "addedAt", "repliedAt", "sentAt", "attempt", "parentId", "branchIds", "fromTaskId", "codeRepoId")
	orItemMask = flowharness.Mask("createdAt", "expiresAt", "parentTaskId", "codeRepoId")

	// orchStepYML is the parent task's one step: it runs without a repo.
	orchStepYML = "  - id: plan\n    name: Plan\n    kind: agent\n    outside_repo: true\n    timeout: 1m\n    prompt: plan the next pass\n"
	// childSteps is a child's workflow: an agent step, then a manual one the user closes.
	childSteps = agentStep("one", "") + "  - id: ship\n    name: Ship\n    kind: manual\n"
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
	saveWorkflow(t, app, "orch", flowYAML("orch", orchStepYML))
	saveWorkflow(t, app, "flow", flowYAML("flow", childSteps))
	saveWorkflow(t, app, "manual", flowYAML("manual", "  - id: ship\n    name: Ship\n    kind: manual\n"))
	orch, err := app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Ship login", WorkflowID: "orch"})
	if err != nil {
		t.Fatalf("CreateTask: %v", err)
	}
	return &orFixture{app: app, api: rec.ID, orch: orch}
}

func (f *orFixture) startPass(t *testing.T) {
	t.Helper()
	if _, err := f.app.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: f.orch.ID}); err != nil {
		t.Fatalf("StartRun: %v", err)
	}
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
	Workflow     struct {
		ID   string `json:"id"`
		Name string `json:"name"`
	} `json:"workflow"`
	Repos []struct {
		CodeRepoID string `json:"codeRepoId"`
		Name       string `json:"name"`
		Base       string `json:"base"`
	} `json:"repos"`
	Brief string `json:"brief"`
}

func itemPayload(t *testing.T, it approvals.Item) taskItemPayload {
	t.Helper()
	var pl taskItemPayload
	if err := json.Unmarshal(it.Payload, &pl); err != nil {
		t.Fatalf("payload: %v", err)
	}
	return pl
}

func fakeFileOrEmpty(app *flowharness.App, name string) string {
	raw, err := os.ReadFile(filepath.Join(app.FakeDir, name))
	if err != nil {
		return ""
	}
	return string(raw)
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
	// One finished pass gives the parent its workflow snapshot on the board.
	f.startPass(t)
	waitRun(t, f.app, f.orch.ID, "plan", "done")

	first := f.spawn(createArgs("API login", "flow", brief, agentmcp.CreateTaskRepo{Repo: "api", Base: "main"}))
	it := waitTaskItem(t, f.app)
	if it.Origin.Task != "Ship login" || it.Target.Name != "API login" || it.Operation.Class != "create" {
		t.Fatalf("item = %+v, want the parent's request for API login", it)
	}
	pl := itemPayload(t, it)
	if pl.ParentTaskID != f.orch.ID || pl.Workflow.ID != "flow" || len(pl.Repos) != 1 || pl.Repos[0].Base != "main" || pl.Repos[0].Name != "api" || pl.Brief != brief {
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
	if len(hs) != 1 || hs[0].Source != "orchestrator" || hs[0].State != "handed" || hs[0].ToStepID != "one" || hs[0].Body != brief || hs[0].FromStepName != "Ship login" || hs[0].FromTaskID != f.orch.ID {
		t.Fatalf("child handovers = %+v, want the brief into step one", hs)
	}
	f.app.Contract(t, orScenario, "AdeTaskService.Board#orchestrator", b, orBoardMask)

	br := branchOf(t, b, childID, f.api)
	if _, err := f.app.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: childID, BranchNames: map[string]string{br.ID: "feat/api-login"}}); err != nil {
		t.Fatal(err)
	}
	waitRun(t, f.app, childID, "one", "done")
	if got := fakeFile(t, f.app, "api-1.prompt"); !strings.Contains(got, brief) {
		t.Fatalf("child prompt = %q, want the brief", got)
	}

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

func TestOrchestratorPass(t *testing.T) {
	f := newORFixture(t, []fakeagent.Action{{Name: "done"}, {Name: "done"}}, nil)
	f.startPass(t)
	waitRun(t, f.app, f.orch.ID, "plan", "done")
	testx.WaitUntil(t, waitFor, func() bool { return len(handovers(t, f.app, f.orch.ID)) > 0 })
	if hs := handovers(t, f.app, f.orch.ID); len(hs) != 1 || hs[0].ToStepID != "done" || hs[0].Body != "summary-done" {
		t.Fatalf("pass 1 handovers = %+v, want the final run row", hs)
	}

	msg := "Focus on the API tasks."
	args := adewire.NextPassArgs{TaskID: f.orch.ID, Notes: &msg}
	res, err := f.app.W.AdeTask.NextPass(ctx, args)
	if err != nil || res.StepID != "plan" || !res.Started {
		t.Fatalf("NextPass = %+v, %v, want plan started", res, err)
	}
	f.app.Contract(t, orScenario, "args:AdeTaskService.NextPass", args)
	f.app.Contract(t, orScenario, "AdeTaskService.NextPass", res)
	testx.WaitUntil(t, waitFor, func() bool {
		r, ok := latestRun(t, f.app, f.orch.ID, "plan")
		return ok && r.Attempt >= 2 && r.State == "done"
	})

	// The run's prompt carries the message and the previous pass's final handover.
	prompt := fakeFile(t, f.app, "tasks-2.prompt")
	if !strings.Contains(prompt, msg) || !strings.Contains(prompt, "summary-done") {
		t.Fatalf("pass 2 prompt = %q, want the message and the previous handover", prompt)
	}
	hs := handovers(t, f.app, f.orch.ID)
	var pass *adewire.Handover
	for i := range hs {
		if hs[i].Source == "pass" {
			pass = &hs[i]
		}
	}
	if pass == nil || pass.State != "handed" || pass.FromStepID != "done" || pass.ToStepID != "plan" || !strings.Contains(pass.Body, msg) || !strings.Contains(pass.Body, "summary-done") {
		t.Fatalf("handovers = %+v, want a handed pass row done -> plan", hs)
	}
	// Pass 1's run stays history behind the watermark.
	task := taskByID(t, f.app, f.orch.ID)
	if len(task.Runs) != 2 || task.Since["plan/"] != 1 {
		t.Fatalf("task runs = %d, since = %v, want two runs and pass 1 behind the watermark", len(task.Runs), task.Since)
	}

	fresh, err := f.app.W.AdeTask.CreateTask(ctx, adewire.CreateTaskArgs{Title: "Idle", WorkflowID: "orch"})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := f.app.W.AdeTask.NextPass(ctx, adewire.NextPassArgs{TaskID: fresh.ID}); errCode(err) != "E_BAD_REQUEST" {
		t.Fatalf("NextPass on an unfinished task: %v, want E_BAD_REQUEST", err)
	}
}

func TestOrchestratorChildChain(t *testing.T) {
	f := newORFixture(t, []fakeagent.Action{{Name: "done"}, {Name: "done"}}, []fakeagent.Action{{Name: "done"}})
	f.startPass(t)
	ids := [2]string{
		f.spawnApproved(t, createArgs("With notes", "flow", "brief one", agentmcp.CreateTaskRepo{Repo: "api"})),
		f.spawnApproved(t, createArgs("Without row", "manual", "brief two")),
	}
	waitRun(t, f.app, f.orch.ID, "plan", "done")

	// The first child runs, then the user closes its last stage with notes.
	br := branchOf(t, board(t, f.app), ids[0], f.api)
	if _, err := f.app.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: ids[0], BranchNames: map[string]string{br.ID: "feat/with-notes"}}); err != nil {
		t.Fatal(err)
	}
	waitRun(t, f.app, ids[0], "one", "done")
	notes := "Endpoints: POST /login."
	if _, err := f.app.W.AdeTask.StepDone(ctx, adewire.StepDoneArgs{TaskID: ids[0], Notes: &notes}); err != nil {
		t.Fatal(err)
	}
	if _, err := f.app.W.AdeTask.StepDone(ctx, adewire.StepDoneArgs{TaskID: ids[1]}); err != nil {
		t.Fatal(err)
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
	if m := mirrors[0]; m.State != "note" || m.FromTaskID != ids[1] || m.FromTaskTitle != "Without row" || m.Body != "" {
		t.Fatalf("mirror of the second child = %+v, want an empty note", m)
	}
	if m := mirrors[1]; m.State != "note" || m.FromTaskID != ids[0] || m.FromTaskTitle != "With notes" || m.Body != notes || m.FromStepName != "Ship" {
		t.Fatalf("mirror of the first child = %+v, want the final notes", m)
	}
	f.app.Contract(t, orScenario, "AdeTaskService.Handovers#parent", adewire.HandoversResult{Handovers: hs}, orBoardMask)
	if err := f.app.W.AdeTask.UpdateHandover(ctx, adewire.UpdateHandoverArgs{ID: mirrors[1].ID, Body: "edited"}); errCode(err) != "E_BAD_REQUEST" {
		t.Fatalf("editing a child row: %v, want E_BAD_REQUEST", err)
	}
	if got := taskByID(t, f.app, f.orch.ID); got.HandoverIn != nil && got.HandoverIn.Source == "child" || strings.Contains(got.Notes, notes) {
		t.Fatalf("parent = %+v, want child rows out of its handover and notes", got)
	}

	if res, err := f.app.W.AdeTask.NextPass(ctx, adewire.NextPassArgs{TaskID: f.orch.ID}); err != nil || !res.Started {
		t.Fatalf("NextPass = %+v, %v", res, err)
	}
	doc := stateYAML(t, f.app, f.orch.ID, func(d map[string]any) bool {
		kids := stateChildren(d)
		return len(kids) == 2 && kids[0]["finished"] == true
	})
	if first := stateChildren(doc)[0]; first["id"] != ids[1] || first["done"] != true || first["archived"] != false {
		t.Fatalf("newest child = %v, want the second child finished", first)
	}
	testx.WaitUntil(t, waitFor, func() bool { return fakeFileOrEmpty(f.app, "tasks-2.prompt") != "" })
	if prompt := fakeFile(t, f.app, "tasks-2.prompt"); strings.Contains(prompt, notes) {
		t.Fatalf("pass 2 prompt = %q, want no child notes in it", prompt)
	}
	// The pass is granted the folders of existing children to read their handovers.
	args := fakeFile(t, f.app, "tasks-2.args")
	for _, id := range ids {
		if folder := dfFolder(t, f.app, id); !strings.Contains(args, folder) {
			t.Fatalf("pass 2 argv lacks the child folder %s:\n%s", folder, args)
		}
	}

	// Archived children stay listed, flagged; a child's state file names its parent.
	if err := f.app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: ids[1]}); err != nil {
		t.Fatal(err)
	}
	doc = stateYAML(t, f.app, f.orch.ID, func(d map[string]any) bool {
		for _, c := range stateChildren(d) {
			if c["id"] == ids[1] && c["archived"] == true && c["finished"] == true {
				return true
			}
		}
		return false
	})
	for _, c := range stateChildren(doc) {
		if c["id"] == ids[0] && (c["archived"] != false || !strings.Contains(fmt.Sprint(c["preview"]), notes)) {
			t.Fatalf("live child = %v", c)
		}
	}
	child := stateYAML(t, f.app, ids[0], func(d map[string]any) bool { c, _ := d["chain"].(map[string]any); return c["parent"] != nil })
	if parent, _ := child["chain"].(map[string]any)["parent"].(map[string]any); parent["id"] != f.orch.ID {
		t.Fatalf("child chain parent = %v, want %s", parent, f.orch.ID)
	}
}

func TestOrchestratorToolGrants(t *testing.T) {
	hold := filepath.Join(t.TempDir(), "hold")
	t.Cleanup(func() { _ = os.WriteFile(hold, nil, 0o644) })
	f := newORFixture(t, []fakeagent.Action{{Name: "done"}},
		[]fakeagent.Action{{Name: "done"}, {WaitFile: hold}, {WaitFile: hold}})
	f.startPass(t)
	waitRun(t, f.app, f.orch.ID, "plan", "done")
	stepTask := createTask(t, f.app, "On api", "flow", f.api)
	br := branchOf(t, board(t, f.app), stepTask.ID, f.api)
	if _, err := f.app.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: stepTask.ID, BranchNames: map[string]string{br.ID: "feat/api-grants"}}); err != nil {
		t.Fatal(err)
	}
	waitRun(t, f.app, stepTask.ID, "one", "done")

	// A step run carries step rows only, whatever the task.
	for _, want := range orchestratorToolNames() {
		for _, file := range []string{"tasks-1.args", "api-1.args"} {
			if args := fakeFile(t, f.app, file); strings.Contains(args, want) {
				t.Errorf("%s carries %q, want it for an orchestrator launch only", file, want)
			}
		}
	}

	// The TUI launch with no run is the orchestrator: a top-level task gets create_task, a child
	// task gets the same rows without it.
	adHoc := func(taskID, name string) adewire.Launch {
		row := branchOf(t, board(t, f.app), taskID, f.api)
		sb, err := f.app.W.AdeTask.SetTaskBranch(ctx, adewire.SetTaskBranchArgs{BranchID: row.ID, Name: name})
		if err != nil {
			t.Fatal(err)
		}
		l, err := f.app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: sb.ID})
		if err != nil {
			t.Fatal(err)
		}
		return l
	}
	top := createTask(t, f.app, "Top", "manual", f.api)
	if cmd := adHoc(top.ID, "feat/api-top").Command; !strings.Contains(cmd, "create_task") {
		t.Errorf("top-level TUI launch lacks create_task:\n%s", cmd)
	}
	childID := f.spawnApproved(t, createArgs("Child", "manual", "brief", agentmcp.CreateTaskRepo{Repo: "api"}))
	if cmd := adHoc(childID, "feat/api-child").Command; strings.Contains(cmd, "create_task") {
		t.Errorf("child TUI launch carries create_task:\n%s", cmd)
	}
}

// A child whose last step is automatic finishes without StepDone; its parent chain still gets one
// finish row.
func TestOrchestratorChildChainAutomaticFinish(t *testing.T) {
	f := newORFixture(t, nil, []fakeagent.Action{{Name: "done"}})
	saveWorkflow(t, f.app, "auto", flowYAML("auto", agentStep("one", "")+scriptStep("check", "'exit 0'")))
	id := f.spawnApproved(t, createArgs("Automatic", "auto", "brief", agentmcp.CreateTaskRepo{Repo: "api"}))
	br := branchOf(t, board(t, f.app), id, f.api)
	if _, err := f.app.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: id, BranchNames: map[string]string{br.ID: "feat/automatic"}}); err != nil {
		t.Fatal(err)
	}
	waitRun(t, f.app, id, "check", "done")
	testx.WaitUntil(t, waitFor, func() bool { return taskByID(t, f.app, id).EntryStepID == "done" })

	var mirrors []adewire.Handover
	for _, h := range handovers(t, f.app, f.orch.ID) {
		if h.Source == "child" {
			mirrors = append(mirrors, h)
		}
	}
	if len(mirrors) != 1 || mirrors[0].FromTaskID != id || mirrors[0].FromStepName == "" {
		t.Fatalf("parent child rows = %+v, want exactly one named finish row", mirrors)
	}
}

// An archived, unfinished child reports its step by name, like a live one.
func TestOrchestratorArchivedChildStepName(t *testing.T) {
	f := newORFixture(t, []fakeagent.Action{{Name: "done"}}, nil)
	f.startPass(t)
	id := f.spawnApproved(t, createArgs("Open child", "manual", "brief"))
	waitRun(t, f.app, f.orch.ID, "plan", "done")
	stepOf := func(archived bool) func(map[string]any) bool {
		return func(d map[string]any) bool {
			kids := stateChildren(d)
			return len(kids) == 1 && kids[0]["step"] == "Ship" && kids[0]["archived"] == archived && kids[0]["finished"] == false
		}
	}
	stateYAML(t, f.app, f.orch.ID, stepOf(false))
	if err := f.app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: id}); err != nil {
		t.Fatal(err)
	}
	stateYAML(t, f.app, f.orch.ID, stepOf(true))
}

// A second pass sees the first pass's child through the state-file chain and adds none unless
// asked; the child keeps its repo.
func TestOrchestratorSecondPassSeesFirstPassChild(t *testing.T) {
	f := newORFixture(t, []fakeagent.Action{{Name: "done"}, {Name: "done"}}, []fakeagent.Action{{Name: "done"}})
	f.startPass(t)
	childID := f.spawnApproved(t, createArgs("API login", "flow", "wire it", agentmcp.CreateTaskRepo{Repo: "api"}))
	waitRun(t, f.app, f.orch.ID, "plan", "done")
	if _, err := f.app.W.AdeTask.NextPass(ctx, adewire.NextPassArgs{TaskID: f.orch.ID}); err != nil {
		t.Fatalf("NextPass: %v", err)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		r, ok := latestRun(t, f.app, f.orch.ID, "plan")
		return ok && r.Attempt >= 2 && r.State == "done"
	})
	doc := stateYAML(t, f.app, f.orch.ID, func(d map[string]any) bool { return len(stateChildren(d)) == 1 })
	if c := stateChildren(doc)[0]; c["id"] != childID || c["title"] != "API login" {
		t.Fatalf("pass 2 state.yaml children = %v, want the pass 1 child %s", stateChildren(doc), childID)
	}
	kids := childrenOf(t, f.app, f.orch.ID)
	if len(kids) != 1 || kids[0].ID != childID {
		t.Fatalf("children after pass 2 = %+v, want only the pass 1 child", kids)
	}
	var rows int
	if err := f.app.DB().QueryRow(`SELECT count(*) FROM ade_tasks WHERE parent_id = ?`, f.orch.ID).Scan(&rows); err != nil || rows != 1 {
		t.Fatalf("child rows = %d, %v, want 1", rows, err)
	}
	if got := branchOf(t, board(t, f.app), childID, f.api); got.CodeRepoID != f.api {
		t.Fatalf("child branch = %+v, want the api repo it was created with", got)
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

// state.yaml carries the step list in the text the state replies print.
func TestStateYAMLSteps(t *testing.T) {
	f := newORFixture(t, []fakeagent.Action{{Name: "done"}}, []fakeagent.Action{{Name: "done"}})
	f.startPass(t)
	waitRun(t, f.app, f.orch.ID, "plan", "done")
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
