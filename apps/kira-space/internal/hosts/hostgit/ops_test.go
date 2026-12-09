package hostgit

import (
	"bytes"
	"context"
	"os"
	"path/filepath"
	"strconv"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/runner/kiragit"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/runnertest"
)

// opsEnv is a seeded host with a local bare origin, the way a host task starts.
type opsEnv struct {
	*fixture
	origin string // bare repository standing in for the remote
	src    string // the user's clone, whose origin it is
	repo   string // host bare repository
	wt     string // task worktree in the host
	store  *repos.HostGitOpsRepo
	n      int // counter for branch names
}

func newOpsEnv(t *testing.T) *opsEnv {
	t.Helper()
	f := newFixture(t)
	e := &opsEnv{fixture: f, origin: t.TempDir(), src: source(t, 2)}
	localGit(t, e.origin, "init", "-q", "--bare", "-b", "main")
	localGit(t, e.src, "remote", "add", "origin", e.origin)
	localGit(t, e.src, "push", "-q", "origin", "main")
	res, err := f.seeder(nil).Seed(context.Background(), f.spec(e.src))
	if err != nil {
		t.Fatalf("seed: %v\n%s", err, f.log())
	}
	e.repo, e.wt = res.Repo, res.Worktree
	db, err := storage.OpenAt(t.TempDir())
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = db.Close() })
	e.store = &repos.HostGitOpsRepo{DB: db.DB}
	b, err := NewBridge(f.link)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = b.Close() })
	f.mu.Lock()
	f.ops = &Ops{
		HostID: "h1", Mirrors: f.mirrors, Bridge: b, Link: f.link, Kira: os.Args[0], Store: e.store,
		Sources: func(string) (string, error) { return e.src, nil },
		// The host's tasks own task/* branches and the scratch branches q<n>, and main too, so
		// the default-branch refusal is the only thing that stops a push of it.
		OwnsBranch: func(_, b string) (bool, error) {
			return strings.HasPrefix(b, "task/") || strings.HasPrefix(b, "q") || b == "main", nil
		},
		OnError: func(err error) { t.Errorf("op store: %v", err) },
	}
	f.mu.Unlock()
	return e
}

// kiraGit runs `kira-git <args>` in the host worktree and returns its exit code and output.
func (e *opsEnv) kiraGit(t *testing.T, args ...string) (int, string) {
	t.Helper()
	var out bytes.Buffer
	code := kiragit.Run(context.Background(), e.state, e.wt, args, &out, &out)
	return code, out.String()
}

func (e *opsEnv) commit(t *testing.T, msg string) {
	t.Helper()
	if _, err := e.exec().Raw(context.Background(), e.wt, []string{"commit", "-q", "--allow-empty", "-m", msg}, ident); err != nil {
		t.Fatal(err)
	}
}

// otherClone pushes a commit to origin's task/x from a second clone, as a teammate would.
func (e *opsEnv) otherClone(t *testing.T, msg string) {
	t.Helper()
	dir := filepath.Join(t.TempDir(), "mate")
	localGit(t, filepath.Dir(dir), "clone", "-q", e.origin, dir)
	localGit(t, dir, "checkout", "-q", "-B", "task/x", "origin/task/x")
	localGit(t, dir, "commit", "-q", "--allow-empty", "-m", msg)
	localGit(t, dir, "push", "-q", "origin", "task/x")
}

func TestKiraGitPushPullFetch(t *testing.T) {
	e := newOpsEnv(t)
	e.commit(t, "agent one")
	code, out := e.kiraGit(t, "push")
	if code != 0 || !strings.Contains(out, "push origin task/x: ok") {
		t.Fatalf("push: exit %d\n%s", code, out)
	}
	if got, want := localGit(t, e.origin, "log", "-1", "--format=%s", "task/x"), "agent one"; got != want {
		t.Fatalf("origin task/x tip %q, want %q", got, want)
	}

	e.otherClone(t, "teammate")
	if code, out = e.kiraGit(t, "fetch"); code != 0 || !strings.Contains(out, "fetch origin: ok") {
		t.Fatalf("fetch: exit %d\n%s", code, out)
	}
	if got := localGit(t, e.repo, "log", "-1", "--format=%s", "refs/remotes/origin/task/x"); got != "teammate" {
		t.Fatalf("fetch brought %q", got)
	}
	if got := localGit(t, e.wt, "log", "-1", "--format=%s", "HEAD"); got != "agent one" {
		t.Fatalf("fetch moved the worktree to %q", got)
	}
	if code, out = e.kiraGit(t, "pull"); code != 0 {
		t.Fatalf("pull: exit %d\n%s", code, out)
	}
	if got := localGit(t, e.wt, "log", "-1", "--format=%s", "HEAD"); got != "teammate" {
		t.Fatalf("pull left the worktree at %q", got)
	}

	// Diverged: the agent and a teammate both commit. Pull stops with git's message and exit 1.
	e.commit(t, "agent two")
	e.otherClone(t, "teammate two")
	code, out = e.kiraGit(t, "pull")
	if code != 1 || !strings.Contains(out, "fast-forward") {
		t.Fatalf("diverged pull: exit %d\n%s", code, out)
	}
	if got := localGit(t, e.wt, "log", "-1", "--format=%s", "HEAD"); got != "agent two" {
		t.Fatalf("a refused pull moved the worktree to %q", got)
	}

	// A rejected push is git's message and exit 1, never a silent success.
	if code, out = e.kiraGit(t, "push"); code != 1 || !strings.Contains(out, "rejected") {
		t.Fatalf("rejected push: exit %d\n%s", code, out)
	}

	rows, err := e.store.ListByHost("h1", 20)
	if err != nil {
		t.Fatal(err)
	}
	states := map[string]int{}
	for _, r := range rows {
		states[r.Op+":"+r.State]++
	}
	want := map[string]int{"push:done": 1, "fetch:done": 1, "pull:done": 1, "pull:blocked": 1, "push:blocked": 1}
	for k, n := range want {
		if states[k] != n {
			t.Errorf("host_git_ops %s = %d, want %d (all: %v)", k, states[k], n, states)
		}
	}
	if code, out = e.kiraGit(t, "status"); code != 0 || !strings.Contains(out, "pull task/x") || !strings.Contains(out, "failed") {
		t.Fatalf("status: exit %d\n%s", code, out)
	}
}

func TestKiraGitOfflineQueueRunsOnReconnect(t *testing.T) {
	e := newOpsEnv(t)
	e.cl.Close() // the desktop goes away
	// The daemon notices a moment later; until then a push still goes through, each one on its own
	// branch, so the first queued branch is the one that waits.
	var queued string
	runnertest.WaitFor(t, 10*time.Second, "the daemon to drop the desktop", func() bool {
		branch := "q" + strconv.Itoa(e.n)
		e.n++
		localGit(t, e.wt, "branch", branch)
		code, out := e.kiraGit(t, "push", branch)
		if code != 75 {
			return false
		}
		queued = branch
		if !strings.Contains(out, "desktop offline, queued as op ") {
			t.Fatalf("queued output:\n%s", out)
		}
		return true
	})
	if _, err := localGitErr(e.origin, "rev-parse", "--verify", "-q", "refs/heads/"+queued); err == nil {
		t.Fatal("nothing reaches origin while the desktop is away")
	}
	if _, out := e.kiraGit(t, "status"); !strings.Contains(out, "push "+queued) || !strings.Contains(out, "queued") {
		t.Fatalf("status shows the queue:\n%s", out)
	}

	// The desktop returns: the daemon hands the op over and origin gets the branch.
	e.link.set(e.desktop(t))
	runnertest.WaitFor(t, 30*time.Second, "the queued push to reach origin", func() bool {
		_, err := localGitErr(e.origin, "rev-parse", "--verify", "-q", "refs/heads/"+queued)
		return err == nil
	})
	runnertest.WaitFor(t, 10*time.Second, "the op to be recorded done and replayed", func() bool {
		rows, err := e.store.ListByHost("h1", 50)
		for _, r := range rows {
			if r.Branch == queued && r.State == OpDone && r.Replayed {
				return err == nil
			}
		}
		return false
	})
}

// A routed op for a repository this host was never seeded with is refused, creates no mirror and
// reaches no origin.
func TestRoutedOpRefusesUnseededRepo(t *testing.T) {
	e := newOpsEnv(t)
	op := &proto.RoutedOp{Op: proto.OpPull, Repo: "stranger", Branch: "task/x", Dir: e.wt, GitDir: e.repo, Runner: "/opt/kira/bin/kira-runner"}
	for _, kind := range []string{proto.OpPull, proto.OpPush, proto.OpFetch} {
		op.Op = kind
		err := e.ops.run(context.Background(), op, func(string, ...any) {})
		if err == nil || !strings.Contains(err.Error(), "not seeded") {
			t.Fatalf("%s: %v", kind, err)
		}
	}
	if p, _ := e.mirrors.Path("stranger"); p != "" {
		if _, err := os.Stat(p); err == nil {
			t.Fatalf("mirror %s was created", p)
		}
	}
}

// A routed push ships only a branch a task of this host owns, and never the repository's default
// branch: the user's credentials do not carry whatever an agent names.
func TestRoutedPushRefusesForeignAndDefaultBranches(t *testing.T) {
	e := newOpsEnv(t)
	localGit(t, e.src, "remote", "set-head", "origin", "main")
	localGit(t, e.wt, "branch", "evil")
	for _, tc := range []struct{ branch, want string }{
		{"evil", "not a branch of a task in this host"},
		{"main", "the default branch is not pushed from a host"},
	} {
		code, out := e.kiraGit(t, "push", tc.branch)
		if code == 0 || !strings.Contains(out, tc.want) {
			t.Errorf("push %s: exit %d, want a refusal saying %q\n%s", tc.branch, code, tc.want, out)
		}
	}
	if got, err := localGitErr(e.origin, "rev-parse", "--verify", "-q", "refs/heads/evil"); err == nil {
		t.Errorf("evil reached origin at %s", got)
	}
	if got := localGit(t, e.origin, "rev-parse", "main"); got != localGit(t, e.src, "rev-parse", "main") {
		t.Errorf("origin main moved to %s", got)
	}
	e.ops.OwnsBranch = nil
	if code, out := e.kiraGit(t, "push"); code == 0 || !strings.Contains(out, "not allowed from this host") {
		t.Errorf("a host with no branch check pushed: exit %d\n%s", code, out)
	}
}

// A new runner version's op ids restart at 1: they never overwrite the old version's rows.
func TestHostGitOpsKeyedByRunnerVersion(t *testing.T) {
	e := newOpsEnv(t)
	for _, ver := range []string{"v1", "v2"} {
		rec := OpRecord{HostID: "h2", RunnerVer: ver, OpID: 1, Op: "push", RepoID: "r", State: OpBlocked, Reason: ver, CreatedMs: 10}
		if err := e.store.Put(rec); err != nil {
			t.Fatal(err)
		}
	}
	rows, err := e.store.ListByHost("h2", 10)
	if err != nil || len(rows) != 2 {
		t.Fatalf("rows %+v, %v", rows, err)
	}
}
