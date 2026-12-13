package adeflow_test

import (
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

func fakeFileOrEmpty(app *flowharness.App, name string) string {
	raw, err := os.ReadFile(filepath.Join(app.FakeDir, name))
	if err != nil {
		return ""
	}
	return string(raw)
}

func taskByID(t *testing.T, app *flowharness.App, id string) adewire.Task {
	t.Helper()
	return taskOf(t, board(t, app), id)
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
