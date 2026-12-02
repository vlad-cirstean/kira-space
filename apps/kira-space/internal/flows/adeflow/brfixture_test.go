package adeflow_test

import (
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// brFixture: two repos (api, web) and a task on them, for the flows that need a task with branches.

var (
	brMask      = flowharness.Mask("id", "taskId", "createdAt", "expiresAt", "codeRepoId")
	nanoFolder  = regexp.MustCompile(`^wt_[0-9a-hjkmnp-tv-z]{10}$`)
	onceStepYML = "  - id: one\n    name: one\n    kind: agent\n    runs_on: once\n    timeout: 1m\n    prompt: ask for branches\n"
)

type brFixture struct {
	app  *flowharness.App
	repo *flowharness.Repo // the api clone
	api  string
	web  string
	task adewire.Task
	// gitSessions counts the git-scope sessions agentCreate opened.
	gitSessions int
}

// newBRFixture registers api and web and makes a task on both (or api alone).
func newBRFixture(t *testing.T, actions []fakeagent.Action, steps string, both bool, opts ...flowharness.Opt) *brFixture {
	t.Helper()
	app := flowharness.New(t, opts...)
	claude(app, map[string][]fakeagent.Action{"*": actions})
	apiRepo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	webRepo, _ := cloneWithMain(app, filepath.Join(app.Work, "web"))
	api, web := importRepo(t, app, apiRepo.Dir), importRepo(t, app, webRepo.Dir)
	saveWorkflow(t, app, "flow", flowYAML("flow", steps))
	ids := []string{api.ID}
	if both {
		ids = append(ids, web.ID)
	}
	return &brFixture{app: app, repo: apiRepo, api: api.ID, web: web.ID, task: createTask(t, app, "Fix login", "flow", ids...)}
}

func (f *brFixture) startRun(t *testing.T) {
	t.Helper()
	if _, err := f.app.W.AdeTask.StartRun(ctx, adewire.StartRunArgs{TaskID: f.task.ID}); err != nil {
		t.Fatalf("StartRun: %v", err)
	}
}

// createFirst runs the first agent run: the run just ends.
func (f *brFixture) createFirst(t *testing.T) {
	t.Helper()
	f.startRun(t)
	waitRun(t, f.app, f.task.ID, "one", "done")
}

// resultOf waits for the n-th reply of a state action and returns its recorded JSON.
func (f *brFixture) resultOf(t *testing.T, action string, n int) string {
	t.Helper()
	var raw []byte
	testx.WaitUntil(t, waitFor, func() bool {
		var err error
		raw, err = os.ReadFile(filepath.Join(f.app.FakeDir, "mcp-"+action+"-"+strconv.Itoa(n)+".json"))
		return err == nil && len(raw) > 0
	})
	return string(raw)
}

// pushBase creates name from main with one commit and pushes it, then resets the local copy to main:
// only origin holds the commit. It returns the origin tip.
func (f *brFixture) pushBase(t *testing.T, name string) string {
	t.Helper()
	f.repo.Git("checkout", "-q", "-b", name, "main")
	sha := f.repo.Commit("work on "+name, map[string]string{strings.ReplaceAll(name, "/", "-") + ".txt": name + "\n"})
	f.repo.Git("push", "-q", "origin", name)
	f.repo.Checkout("main")
	f.repo.Git("branch", "-f", name, "main")
	return sha
}

// branchNamed is the task's branch row with that name.
func (f *brFixture) branchNamed(t *testing.T, name string) adewire.Branch {
	t.Helper()
	for _, br := range board(t, f.app).Branches {
		if br.TaskID == f.task.ID && br.Name == name {
			return br
		}
	}
	t.Fatalf("task has no branch %q", name)
	return adewire.Branch{}
}

func headOf(t *testing.T, dir string) string {
	t.Helper()
	out, err := exec.Command("git", "-C", dir, "rev-parse", "HEAD").Output()
	if err != nil {
		t.Fatalf("git rev-parse HEAD in %s: %v", dir, err)
	}
	return strings.TrimSpace(string(out))
}

func (f *brFixture) branchName(t *testing.T, repoID string) string {
	t.Helper()
	return branchOf(t, board(t, f.app), f.task.ID, repoID).Name
}

// agentOps waits for the finished agent ops of kind under the tool's mcp ops (one op per call), at
// least n of them, and checks their task.
func (f *brFixture) agentOps(t *testing.T, kind, tool string, n int) []oplog.Record {
	t.Helper()
	var got []oplog.Record
	testx.WaitUntil(t, waitFor, func() bool {
		got = got[:0]
		rows := opsNow(t, f.app)
		calls := map[string]bool{}
		for _, r := range rows {
			if r.Category == oplog.CategoryMCP && r.Kind == tool {
				calls[r.ID] = true
			}
		}
		for _, r := range rows {
			if r.Category == oplog.CategoryAgent && r.Kind == kind && calls[r.ParentID] && r.Status != oplog.StatusRunning {
				got = append(got, r)
			}
		}
		return len(got) >= n
	})
	for _, r := range got {
		if r.TaskID != f.task.ID {
			t.Fatalf("%s op %+v is not for task %s", kind, r, f.task.ID)
		}
	}
	return got
}

// agentOp is agentOps for the one op of kind.
func (f *brFixture) agentOp(t *testing.T, kind, tool string) oplog.Record {
	t.Helper()
	got := f.agentOps(t, kind, tool, 1)
	if len(got) != 1 {
		t.Fatalf("%s ops under %s = %+v, want one", kind, tool, got)
	}
	return got[0]
}

func opError(r oplog.Record) string {
	if r.Error == nil {
		return ""
	}
	return *r.Error
}

// donorHolds puts name on another task, checked out in its own worktree, so asking for it needs the user.
func (f *brFixture) donorHolds(t *testing.T, name string) {
	t.Helper()
	f.repo.Git("branch", name)
	donor := createTask(t, f.app, "Donor", "flow")
	if _, err := f.app.W.AdeTask.AddExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: f.api, Name: name, TaskID: donor.ID}); err != nil {
		t.Fatalf("AddExistingBranch %s: %v", name, err)
	}
}

func headRef(t *testing.T, dir string) string {
	t.Helper()
	return gitOut(t, dir, "rev-parse", "--abbrev-ref", "HEAD")
}

// noApproval checks that the task never raised an approval: no item, no approval op.
func (f *brFixture) noApproval(t *testing.T) {
	t.Helper()
	items, err := f.app.W.ApprovalsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	if len(items) != 0 {
		t.Fatalf("approval items = %+v, want none", items)
	}
	if op, ok := findOp(opsNow(t, f.app), oplog.CategoryAgent, "agentApproval"); ok {
		t.Fatalf("approval op %+v, want none", op)
	}
}
