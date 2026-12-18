package adeflow_test

import (
	"os"
	"os/exec"
	"path/filepath"
	"regexp"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// brFixture: two repos (api, web) and a task on them, for flows needing a task with branches.

var (
	brMask     = flowharness.Mask("id", "taskId", "createdAt", "expiresAt", "codeRepoId")
	nanoFolder = regexp.MustCompile(`^wt_[0-9a-hjkmnp-tv-z]{10}$`)
)

type brFixture struct {
	app     *flowharness.App
	repo    *flowharness.Repo // the api clone
	webRepo *flowharness.Repo
	api     string
	web     string
	task    adewire.Task
	sid     string // last session started
}

// newBRFixture registers api and web and makes a task on both (or api alone).
func newBRFixture(t *testing.T, actions []fakeagent.Action, both bool, opts ...flowharness.Opt) *brFixture {
	t.Helper()
	app := flowharness.New(t, append([]flowharness.Opt{flowharness.WithTrackerGrace(time.Second)}, opts...)...)
	claude(app, map[string][]fakeagent.Action{"*": actions})
	apiRepo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	webRepo, _ := cloneWithMain(app, filepath.Join(app.Work, "web"))
	api, web := importRepo(t, app, apiRepo.Dir), importRepo(t, app, webRepo.Dir)
	ids := []string{api.ID}
	if both {
		ids = append(ids, web.ID)
	}
	return &brFixture{app: app, repo: apiRepo, webRepo: webRepo, api: api.ID, web: web.ID, task: createTask(t, app, "Fix login", ids...)}
}

// start names the task's api branch and opens an ad hoc agent session on it.
func (f *brFixture) start(t *testing.T, branch string) adewire.Launch {
	t.Helper()
	l := f.app.LaunchAgentOn(t, f.task.ID, f.api, branch)
	f.app.OpenLaunch(t, l)
	f.sid = l.SessionID
	return l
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

func headRef(t *testing.T, dir string) string {
	t.Helper()
	return gitOut(t, dir, "rev-parse", "--abbrev-ref", "HEAD")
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
