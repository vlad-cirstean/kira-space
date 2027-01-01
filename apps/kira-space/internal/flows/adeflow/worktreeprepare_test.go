package adeflow_test

import (
	"context"
	"encoding/json"
	"errors"
	"os"
	"path/filepath"
	"strings"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"

	"github.com/kirathecat/kira-studio/internal/flowtest"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/approvals"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// state worktree.prepare. Contract ade-worktree-prepare: tests/ui/ade-v2-worktree-prepare.spec.ts
// reads these.

const prepScenario = "ade-worktree-prepare"

var prepItemMask = flowtest.Mask("createdAt", "expiresAt", "taskId")

type prepFixture struct {
	*orFixture
	web, lib string
	call     agentmcp.SpaceCall
}

// newPrepFixture is a live task with api (worktree), web (draft row of the agent's own) and lib
// (someone else's remote-only branch sara/topic); web and lib have a prepare script.
func newPrepFixture(t *testing.T, live bool, opts ...wireapp.Opt) *prepFixture {
	t.Helper()
	f := &prepFixture{orFixture: newORFixture(t, nil, liveActions(t), opts...)}
	webRepo, _ := cloneWithMain(f.app, filepath.Join(f.app.Work, "web"))
	f.web = importRepo(t, f.app, webRepo.Dir).ID
	libRepo, _ := cloneWithMain(f.app, filepath.Join(f.app.Work, "lib"))
	libRepo.Git("checkout", "-q", "-b", "sara/topic", "main")
	libRepo.Commit("topic", map[string]string{"b.txt": "topic\n"})
	libRepo.Git("push", "-q", "origin", "sara/topic")
	libRepo.Git("checkout", "-q", "main")
	libRepo.Git("branch", "-q", "-D", "sara/topic")
	libRepo.Git("config", "user.email", "me@example.com")
	f.lib = importRepo(t, f.app, libRepo.Dir).ID
	if live {
		f.live(t)
	}
	f.call = agentmcp.SpaceCall{TaskID: f.orch.ID, Role: agentmcp.RoleOrchestrator}
	return f
}

func (f *prepFixture) addRows(t *testing.T) {
	t.Helper()
	if _, err := f.app.W.AdeTask.AddTaskRepo(ctx, adewire.AddTaskRepoArgs{TaskID: f.orch.ID, CodeRepoID: f.web}); err != nil {
		t.Fatal(err)
	}
	if _, err := f.app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: f.lib, Name: "sara/topic", TaskID: f.orch.ID}); err != nil {
		t.Fatal(err)
	}
}

type prepOutcome struct {
	res agentmcp.PrepareResult
	err error
}

func (f *prepFixture) prepare(t *testing.T, repo string) <-chan prepOutcome {
	return f.prepareAs(t, f.call, repo)
}

// prepareAs calls state worktree.prepare with a grant of call's task and returns the pending reply.
func (f *prepFixture) prepareAs(t *testing.T, call agentmcp.SpaceCall, repo string) <-chan prepOutcome {
	t.Helper()
	grant, err := f.app.Test.AgentGrant(ctx, testseam.AgentGrantArgs{TaskID: call.TaskID, Role: call.Role, Space: true})
	if err != nil {
		t.Fatalf("AgentGrant: %v", err)
	}
	agent := f.app.AgentTools(grant)
	args := map[string]any{}
	if repo != "" {
		args["repo"] = repo
	}
	out := make(chan prepOutcome, 1)
	go func() {
		var o prepOutcome
		res, err := agent.CallTool(context.Background(), &mcp.CallToolParams{Name: "state", Arguments: map[string]any{"action": "worktree.prepare", "args": args}})
		switch {
		case err != nil:
			o.err = err
		case res.IsError:
			o.err = errors.New(resultText(res))
		default:
			var raw []byte
			if raw, o.err = json.Marshal(res.StructuredContent); o.err == nil {
				o.err = json.Unmarshal(raw, &o.res)
			}
		}
		out <- o
	}()
	return out
}

func wantPrepare(t *testing.T, out <-chan prepOutcome) agentmcp.PrepareResult {
	t.Helper()
	select {
	case o := <-out:
		if o.err != nil {
			t.Fatalf("worktree.prepare: %v", o.err)
		}
		return o.res
	case <-time.After(30 * time.Second):
		t.Fatal("worktree.prepare did not return")
	}
	return agentmcp.PrepareResult{}
}

func prepItems(app *wireapp.App) []approvals.Item {
	all, err := app.W.ApprovalsSvc.List()
	if err != nil {
		return nil
	}
	var out []approvals.Item
	for _, it := range all {
		if it.Kind == approvals.KindWorktreePrepare {
			out = append(out, it)
		}
	}
	return out
}

func waitPrepItem(t *testing.T, app *wireapp.App) approvals.Item {
	t.Helper()
	var got approvals.Item
	testx.WaitUntil(t, waitFor, func() bool {
		items := prepItems(app)
		if len(items) == 1 {
			got = items[0]
		}
		return len(items) == 1
	})
	return got
}

func itemOf(t *testing.T, res agentmcp.PrepareResult, id string) agentmcp.Item {
	t.Helper()
	for _, it := range res.Items {
		if it.ID == id {
			return it
		}
	}
	t.Fatalf("reply %+v has no item %q", res.Items, id)
	return agentmcp.Item{}
}

// stateRepo waits for state.yaml's row of repo to satisfy ok.
func (f *prepFixture) stateRepo(t *testing.T, repo string, ok func(map[string]any) bool) map[string]any {
	t.Helper()
	var row map[string]any
	stateYAML(t, f.app, f.orch.ID, func(d map[string]any) bool {
		rows, _ := d["repos"].([]any)
		for _, r := range rows {
			m, _ := r.(map[string]any)
			if m["repo"] == repo && ok(m) {
				row = m
				return true
			}
		}
		return false
	})
	return row
}

func (f *prepFixture) rowOf(t *testing.T, repoID string) adewire.Branch {
	t.Helper()
	return branchOf(t, board(t, f.app), f.orch.ID, repoID)
}

func (f *prepFixture) waitWorktree(t *testing.T, repoID string) adewire.Branch {
	t.Helper()
	var br adewire.Branch
	testx.WaitUntil(t, waitFor, func() bool {
		br = f.rowOf(t, repoID)
		return br.Worktree != "" && br.Setup != nil && br.Setup.State == "ready"
	})
	return br
}

func TestWorktreePrepare(t *testing.T) {
	f := newPrepFixture(t, true, wireapp.WithTaskRequestWait(30*time.Second))
	f.addRows(t)
	flag := filepath.Join(t.TempDir(), "go")
	setPrepare(t, f.app, f.web, "while [ ! -e "+flag+" ]; do sleep 0.1; done\necho ran > prepared.marker")
	setPrepare(t, f.app, f.lib, "echo ran >> prepared.marker")

	// Not prepared yet: no worktree for the draft and the foreign row.
	f.stateRepo(t, "web", func(r map[string]any) bool { return r["prepare"] == "none" && r["note"] != nil })

	// An own row needs no approval: the worktree is made and the script runs.
	res := wantPrepare(t, f.prepare(t, "web"))
	if it := itemOf(t, res, "web"); it.Status != agentmcp.StatusWaiting {
		t.Fatalf("web item = %+v, want waiting while the script runs", it)
	}
	if n := len(prepItems(f.app)); n != 0 {
		t.Fatalf("approval items for an own row = %d, want 0", n)
	}
	f.stateRepo(t, "web", func(r map[string]any) bool { return r["prepare"] == "running" })
	if err := os.WriteFile(flag, nil, 0o644); err != nil {
		t.Fatal(err)
	}
	web := f.waitWorktree(t, f.web)
	if web.Name == "" || !strings.Contains(web.Worktree, f.orch.ID) {
		t.Fatalf("web row = name %q worktree %q, want a named branch in the task worktree folder", web.Name, web.Worktree)
	}
	if _, err := os.Stat(filepath.Join(web.Worktree, "prepared.marker")); err != nil {
		t.Fatalf("prepare script did not run in the worktree: %v", err)
	}
	f.stateRepo(t, "web", func(r map[string]any) bool { return r["prepare"] == "ready" && r["worktree"] == web.Worktree })
	if it := itemOf(t, wantPrepare(t, f.prepare(t, "web")), "web"); it.Status != agentmcp.StatusDone || !strings.Contains(it.Message, web.Worktree) {
		t.Fatalf("second call item = %+v, want done at the worktree", it)
	}

	// Someone else's branch asks first; a second call while the item is open answers waiting.
	first := f.prepare(t, "lib")
	item := waitPrepItem(t, f.app)
	if item.Operation.Class != "run" || item.Origin.TaskID != f.orch.ID || item.Target.Name != "Ship login" || !strings.Contains(string(item.Payload), "prepared.marker") {
		t.Fatalf("item = %+v, want the run request with the script", item)
	}
	f.app.Contract(t, prepScenario, "ApprovalsService.List#worktreePrepare", []approvals.Item{item}, prepItemMask)
	f.stateRepo(t, "lib", func(r map[string]any) bool { return r["prepare"] == "approval" })
	again := wantPrepare(t, f.prepare(t, "lib"))
	if it := itemOf(t, again, "worktrees"); it.Status != agentmcp.StatusWaiting || !strings.Contains(it.Message, "already asked") {
		t.Fatalf("second call = %+v, want waiting: already asked", it)
	}
	answerTask(t, f.app, item, true)
	res = wantPrepare(t, first)
	if it := itemOf(t, res, "lib"); it.Status == agentmcp.StatusFailed || it.Status == agentmcp.StatusDenied {
		t.Fatalf("lib item = %+v, want the script started or done", it)
	}
	lib := f.waitWorktree(t, f.lib)
	if !strings.Contains(lib.Worktree, f.orch.ID) {
		t.Fatalf("lib worktree = %q, want the task worktree folder", lib.Worktree)
	}
	if head := gitOut(t, lib.Worktree, "rev-parse", "--abbrev-ref", "HEAD"); head != "HEAD" {
		t.Fatalf("lib worktree HEAD = %q, want detached", head)
	}
	if out := gitOut(t, f.app.Work+"/lib", "branch", "--list", "sara/topic"); out != "" {
		t.Fatalf("local branch list = %q, want no local branch for someone else's work", out)
	}
	if _, err := os.Stat(filepath.Join(lib.Worktree, "prepared.marker")); err != nil {
		t.Fatalf("lib prepare script did not run: %v", err)
	}
	f.stateRepo(t, "lib", func(r map[string]any) bool { return r["prepare"] == "ready" && r["worktree"] == lib.Worktree })
	f.app.Contract(t, prepScenario, "AdeTaskService.Board#prepared", map[string]any{"kind": lib.Kind, "setup": lib.Setup.State, "hasWorktree": lib.Worktree != ""})
}

// A refusal leaves the row without a worktree; an unanswered request times out; archiving
// withdraws an open one.
func TestWorktreePrepareVerdicts(t *testing.T) {
	f := newPrepFixture(t, false, wireapp.WithTaskRequestWait(3*time.Second))
	f.addRows(t)
	setPrepare(t, f.app, f.lib, "echo ran > prepared.marker")

	denied := f.prepare(t, "lib")
	answerTask(t, f.app, waitPrepItem(t, f.app), false)
	res := wantPrepare(t, denied)
	if it := itemOf(t, res, "lib"); it.Status != agentmcp.StatusDenied || !strings.Contains(it.Message, "declined preparing lib") {
		t.Fatalf("denied item = %+v", it)
	}
	if br := f.rowOf(t, f.lib); br.Worktree != "" || br.Setup != nil {
		t.Fatalf("lib row after a denial = worktree %q setup %+v, want none", br.Worktree, br.Setup)
	}

	slow := f.prepare(t, "lib")
	waitPrepItem(t, f.app)
	res = wantPrepare(t, slow)
	if it := itemOf(t, res, "lib"); it.Status != agentmcp.StatusFailed || !strings.Contains(it.Message, "did not answer within 3 seconds") {
		t.Fatalf("timed out item = %+v", it)
	}
	testx.WaitUntil(t, waitFor, func() bool { return len(prepItems(f.app)) == 0 })

	withdrawn := f.prepare(t, "lib")
	waitPrepItem(t, f.app)
	if err := f.app.W.AdeTask.ArchiveTask(ctx, adewire.ArchiveTaskArgs{TaskID: f.orch.ID}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool { return len(prepItems(f.app)) == 0 })
	o := <-withdrawn
	if o.err == nil && itemOf(t, o.res, "lib").Status != agentmcp.StatusFailed {
		t.Fatalf("withdrawn call = %+v, want failed", o.res)
	}
}

// Two calls asked at once: one asks the user, the other answers waiting, never failed.
func TestWorktreePrepareConcurrent(t *testing.T) {
	f := newPrepFixture(t, false, wireapp.WithTaskRequestWait(3*time.Second))
	f.addRows(t)
	setPrepare(t, f.app, f.lib, "echo ran > prepared.marker")

	first, second := f.prepare(t, "lib"), f.prepare(t, "lib")
	// The other call must return while the ask is open: one still unplanned at the answer would
	// ask anew.
	var early prepOutcome
	pending := second
	select {
	case early = <-first:
	case early = <-second:
		pending = first
	}
	answerTask(t, f.app, waitPrepItem(t, f.app), false)
	if early.err != nil {
		t.Fatalf("worktree.prepare: %v", early.err)
	}
	got := map[string]int{}
	for _, res := range []agentmcp.PrepareResult{early.res, wantPrepare(t, pending)} {
		for _, it := range res.Items {
			got[it.Status]++
		}
	}
	if got[agentmcp.StatusDenied] != 1 || got[agentmcp.StatusWaiting] != 1 {
		t.Fatalf("statuses = %v, want one denied and one waiting", got)
	}
}

// A failed script retries on the next call; a draft row is named and created.
func TestWorktreePrepareRetry(t *testing.T) {
	f := newPrepFixture(t, false)
	f.addRows(t)
	setPrepare(t, f.app, f.web, "echo broke >&2; exit 3")
	res := wantPrepare(t, f.prepare(t, "web"))
	var web adewire.Branch
	testx.WaitUntil(t, waitFor, func() bool {
		web = f.rowOf(t, f.web)
		return web.Setup != nil && web.Setup.State == "failed"
	})
	if it := itemOf(t, res, "web"); it.Status == agentmcp.StatusDone {
		t.Fatalf("first item = %+v, want not done", it)
	}
	setPrepare(t, f.app, f.web, "echo fixed > prepared.marker")
	res = wantPrepare(t, f.prepare(t, "web"))
	if it := itemOf(t, res, "web"); it.Status == agentmcp.StatusFailed {
		t.Fatalf("retry item = %+v, want the script started or done", it)
	}
	web = f.waitWorktree(t, f.web)
	if _, err := os.Stat(filepath.Join(web.Worktree, "prepared.marker")); err != nil {
		t.Fatalf("retry did not run the fixed script: %v", err)
	}
}

// A review task: a launch on its unprepared row is refused, prepare makes a detached worktree,
// and Make task switches that folder to the branch without rerunning the script.
func TestWorktreePrepareReviewTask(t *testing.T) {
	f := newPrepFixture(t, false, wireapp.WithTaskRequestWait(30*time.Second))
	setPrepare(t, f.app, f.lib, "echo ran >> prepared.marker")
	res, err := f.app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: f.lib, Name: "sara/topic"})
	if err != nil {
		t.Fatal(err)
	}
	id := res.Task.ID
	row := branchOf(t, board(t, f.app), id, f.lib)
	if _, err := f.app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: row.ID}); err == nil || !strings.Contains(err.Error(), "not prepared: call state worktree.prepare") {
		t.Fatalf("StartAdHoc on an unprepared review row = %v, want the prepare guard", err)
	}

	call := agentmcp.SpaceCall{TaskID: id, Role: agentmcp.RoleOrchestrator}
	out := f.prepareAs(t, call, "")
	answerTask(t, f.app, waitPrepItem(t, f.app), true)
	wantPrepare(t, out)
	var br adewire.Branch
	testx.WaitUntil(t, waitFor, func() bool {
		br = branchOf(t, board(t, f.app), id, f.lib)
		return br.Worktree != "" && br.Setup != nil && br.Setup.State == "ready"
	})
	folder := br.Worktree
	if head := gitOut(t, folder, "rev-parse", "--abbrev-ref", "HEAD"); head != "HEAD" {
		t.Fatalf("HEAD = %q, want detached", head)
	}
	if _, err := f.app.W.AdeTask.StartAdHoc(ctx, adewire.StartAdHocArgs{BranchID: br.ID}); err != nil {
		t.Fatalf("StartAdHoc on the prepared review row: %v", err)
	}

	kind := "task"
	if _, err := f.app.W.AdeTask.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: id, Patch: adewire.TaskPatch{Kind: &kind}}); err != nil {
		t.Fatal(err)
	}
	testx.WaitUntil(t, waitFor, func() bool {
		return gitOut(t, folder, "rev-parse", "--abbrev-ref", "HEAD") == "sara/topic"
	})
	if br = branchOf(t, board(t, f.app), id, f.lib); br.Kind != "mine" || br.Worktree != folder {
		t.Fatalf("after Make task: kind %q worktree %q, want mine in %q", br.Kind, br.Worktree, folder)
	}
	raw, err := os.ReadFile(filepath.Join(folder, "prepared.marker"))
	if err != nil || strings.Count(string(raw), "ran") != 1 {
		t.Fatalf("prepare marker = %q, %v; want the script run once", raw, err)
	}
}
