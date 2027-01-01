package adeflow_test

import (
	"os"
	"os/exec"
	"path/filepath"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adewire"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeagent"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/testx"
)

type (
	repo     = rig.Repo
	bareRepo = rig.Bare
)

// cloneWithMain returns a clone of a fresh bare remote holding one commit on main.
func cloneWithMain(app *wireapp.App, dir string) (*repo, *bareRepo) {
	name := filepath.Base(dir)
	bare := app.NewBare(name + "-remote")
	seed := app.NewRepo(name + "-seed")
	seed.Commit("base", map[string]string{"base.txt": "base\n"})
	bare.PushFrom(seed)
	return bare.Clone(dir), bare
}

// gitOut runs git in dir with the harness environment and returns trimmed stdout.
func gitOut(t *testing.T, dir string, args ...string) string {
	t.Helper()
	cmd := exec.Command("git", args...)
	cmd.Dir = dir
	out, err := cmd.CombinedOutput()
	if err != nil {
		t.Fatalf("git %s in %s: %v\n%s", strings.Join(args, " "), dir, err, out)
	}
	return strings.TrimSpace(string(out))
}

func gitIn(t *testing.T, dir string, args ...string) string {
	t.Helper()
	out, err := exec.Command("git", append([]string{"-C", dir}, args...)...).CombinedOutput()
	if err != nil {
		t.Fatalf("git %s in %s: %v\n%s", strings.Join(args, " "), dir, err, out)
	}
	return strings.TrimSpace(string(out))
}

// commitIn writes name and commits it in dir with the real git.
func commitIn(t *testing.T, dir, name string) {
	t.Helper()
	if err := os.WriteFile(filepath.Join(dir, name), []byte(name+"\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	gitOut(t, dir, "add", "-A")
	gitOut(t, dir, "commit", "-q", "-m", "add "+name)
}

// gitWorktreeAdd runs Bash's git worktree add; from "" checks out an existing branch.
func gitWorktreeAdd(t *testing.T, repoDir, path, branch, from string) {
	t.Helper()
	if from == "" {
		gitIn(t, repoDir, "worktree", "add", "-q", path, branch)
		return
	}
	gitIn(t, repoDir, "worktree", "add", "-q", "-b", branch, path, from)
}

// taskWorktreeRoot is the folder the app offers for the worktrees of one task.
func taskWorktreeRoot(home, taskID string) string {
	return filepath.Join(home, "kira-space-wts", taskID)
}

// bashWorktree adds a worktree for taskID in its task folder the way an agent does in Bash and
// waits for Kira's row.
func bashWorktree(t *testing.T, app *wireapp.App, repoDir, taskID, branch, from string) adewire.Branch {
	t.Helper()
	board(t, app) // opens the repo watcher before the worktree exists
	path := filepath.Join(taskWorktreeRoot(app.Home, taskID), filepath.Base(repoDir), ids.New(ids.Worktree))
	gitWorktreeAdd(t, repoDir, path, branch, from)
	want, _ := filepath.EvalSymlinks(path)
	var got adewire.Branch
	testx.WaitUntil(t, waitFor, func() bool {
		for _, br := range branchesOf(t, app, taskID) {
			if at, _ := filepath.EvalSymlinks(br.Worktree); br.Name == branch && at == want {
				got = br
				return true
			}
		}
		return false
	})
	return got
}

func branchesOf(t *testing.T, app *wireapp.App, taskID string) []adewire.Branch {
	t.Helper()
	var out []adewire.Branch
	for _, br := range board(t, app).Branches {
		if br.TaskID == taskID {
			out = append(out, br)
		}
	}
	return out
}

type brFixture struct {
	app     *wireapp.App
	repo    *repo // the api clone
	webRepo *repo
	api     string
	web     string
	task    adewire.Task
	sid     string // last session started
}

// newBRFixture registers api and web and makes a task on both (or api alone).
func newBRFixture(t *testing.T, actions []fakeagent.Action, both bool, opts ...wireapp.Opt) *brFixture {
	t.Helper()
	app := newApp(t, append([]wireapp.Opt{wireapp.WithTrackerGrace(time.Second)}, opts...)...)
	claude(app, map[string][]fakeagent.Action{"*": actions})
	apiRepo, _ := cloneWithMain(app, filepath.Join(app.Work, "api"))
	webRepo, _ := cloneWithMain(app, filepath.Join(app.Work, "web"))
	api, web := importRepo(t, app, apiRepo.Dir), importRepo(t, app, webRepo.Dir)
	taskRepos := []string{api.ID}
	if both {
		taskRepos = append(taskRepos, web.ID)
	}
	return &brFixture{app: app, repo: apiRepo, webRepo: webRepo, api: api.ID, web: web.ID, task: createTask(t, app, "Fix login", taskRepos...)}
}

func newRemoveFixture(t *testing.T, actions []fakeagent.Action, opts ...wireapp.Opt) *brFixture {
	t.Helper()
	return newBRFixture(t, actions, true, opts...)
}

// start names the task's api branch and opens an ad hoc agent session on it.
func (f *brFixture) start(t *testing.T, branch string) adewire.Launch {
	t.Helper()
	l := f.app.LaunchAgentOn(t, f.task.ID, f.api, branch)
	f.app.OpenLaunch(t, l)
	f.sid = l.SessionID
	return l
}

// sortedRows are the task's rows by name, the order the contract stores.
func (f *brFixture) sortedRows(t *testing.T) []adewire.Branch {
	t.Helper()
	rows := branchesOf(t, f.app, f.task.ID)
	slices.SortFunc(rows, func(a, b adewire.Branch) int { return strings.Compare(a.Name, b.Name) })
	return rows
}

func (f *brFixture) rowNamed(t *testing.T, name string) adewire.Branch {
	t.Helper()
	for _, r := range branchesOf(t, f.app, f.task.ID) {
		if r.Name == name {
			return r
		}
	}
	t.Fatalf("no row %s", name)
	return adewire.Branch{}
}

// agentCreate adds name for the task as the agent does, through Bash, and returns its row.
func (f *brFixture) agentCreate(t *testing.T, repoName, name string) adewire.Branch {
	t.Helper()
	r := f.repo.Dir
	if repoName == "web" {
		r = f.webRepo.Dir
	}
	return bashWorktree(t, f.app, r, f.task.ID, name, "main")
}

// gate is the test side of wireapp.WithGitGate: it holds worktree add and remove until released
// and reads what ran together from the log.
type gate struct {
	dir  string
	base int // log lines before the part under test
}

func (g *gate) release(t *testing.T) {
	t.Helper()
	if err := os.WriteFile(filepath.Join(g.dir, "release"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
}

// hold closes the gate and marks the log position: only lines after it count.
func (g *gate) hold(t *testing.T) {
	t.Helper()
	if err := os.Remove(filepath.Join(g.dir, "release")); err != nil {
		t.Fatal(err)
	}
	raw, _ := os.ReadFile(filepath.Join(g.dir, "log"))
	g.base = strings.Count(string(raw), "\n")
}

// events are the log's `start|end <repo> <op>` entries after hold.
func (g *gate) events() [][3]string {
	raw, _ := os.ReadFile(filepath.Join(g.dir, "log"))
	var out [][3]string
	for i, l := range strings.Split(strings.TrimSpace(string(raw)), "\n") {
		f := strings.Fields(l)
		if len(f) == 3 && i >= g.base {
			out = append(out, [3]string{f[0], f[1], f[2]})
		}
	}
	return out
}

func (g *gate) started(op string) int {
	n := 0
	for _, e := range g.events() {
		if e[0] == "start" && e[2] == op {
			n++
		}
	}
	return n
}

// waitStarts waits until n ops started, so n ops ran together held by the gate.
func (g *gate) waitStarts(t *testing.T, op string, n int) {
	t.Helper()
	testx.WaitUntil(t, waitFor, func() bool { return g.started(op) >= n })
}

// maxConcurrent is the most ops of op running at once, overall and in one repo.
func (g *gate) maxConcurrent(op string) (overall, perRepo int) {
	live := map[string]int{}
	total := 0
	for _, e := range g.events() {
		if e[2] != op {
			continue
		}
		d := 1
		if e[0] == "end" {
			d = -1
		}
		live[e[1]] += d
		total += d
		overall, perRepo = max(overall, total), max(perRepo, live[e[1]])
	}
	return overall, perRepo
}
