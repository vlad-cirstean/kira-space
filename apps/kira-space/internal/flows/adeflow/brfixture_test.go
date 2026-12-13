package adeflow_test

import (
	"path/filepath"
	"regexp"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
)

// brFixture: two repos (api, web) and a task on them, for flows needing a task with branches.

var (
	brMask     = flowharness.Mask("id", "taskId", "createdAt", "expiresAt", "codeRepoId")
	nanoFolder = regexp.MustCompile(`^wt_[0-9a-hjkmnp-tv-z]{10}$`)
)

type brFixture struct {
	app  *flowharness.App
	repo *flowharness.Repo // the api clone
	api  string
	web  string
	task adewire.Task
	sid  string // last session started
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
	return &brFixture{app: app, repo: apiRepo, api: api.ID, web: web.ID, task: createTask(t, app, "Fix login", ids...)}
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
