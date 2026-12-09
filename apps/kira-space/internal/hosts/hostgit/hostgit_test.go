package hostgit

import (
	"context"
	"io"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/pack"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/runnertest"
)

// The test binary is the kira-runner pack-bridge and the kira gitbridge that git's ext:: URLs run.
func TestMain(m *testing.M) {
	if len(os.Args) > 1 && os.Args[1] == "gitbridge" {
		os.Exit(RunBridgeShim(os.Args[2:], os.Environ(), os.Stdin, os.Stdout, os.Stderr))
	}
	runnertest.Main(m)
}

var ident = []string{"GIT_AUTHOR_NAME=t", "GIT_AUTHOR_EMAIL=t@t", "GIT_COMMITTER_NAME=t", "GIT_COMMITTER_EMAIL=t@t"}

func localGit(t testing.TB, dir string, args ...string) string {
	t.Helper()
	cmd := exec.Command("git", args...)
	cmd.Dir = dir
	cmd.Env = append(os.Environ(), ident...)
	out, err := cmd.CombinedOutput()
	if err != nil {
		t.Fatalf("git %v: %v\n%s", args, err, out)
	}
	return strings.TrimSpace(string(out))
}

func localGitErr(dir string, args ...string) (string, error) {
	cmd := exec.Command("git", args...)
	cmd.Dir = dir
	cmd.Env = append(os.Environ(), ident...)
	out, err := cmd.CombinedOutput()
	return string(out), err
}

// source makes the user's clone: branch main with n commits.
func source(t testing.TB, n int) string {
	t.Helper()
	dir := t.TempDir()
	localGit(t, dir, "init", "-q", "-b", "main")
	for i := range n {
		if err := os.WriteFile(filepath.Join(dir, "f.txt"), []byte(strings.Repeat("x", i+1)), 0o644); err != nil {
			t.Fatal(err)
		}
		localGit(t, dir, "add", ".")
		localGit(t, dir, "commit", "-q", "-m", "c"+string(rune('0'+i)))
	}
	return dir
}

// testLink is the host's link; a test swaps the client to model the desktop leaving and returning.
type testLink struct {
	mu sync.Mutex
	c  *client.Client
}

func (l *testLink) Conn(ctx context.Context, _ string) (*client.Conn, error) {
	l.mu.Lock()
	c := l.c
	l.mu.Unlock()
	return c.Wait(ctx)
}

func (l *testLink) set(c *client.Client) {
	l.mu.Lock()
	l.c = c
	l.mu.Unlock()
}

type fixture struct {
	mirrors *Mirrors
	link    *testLink
	cl      *client.Client
	work    string // the host's work volume, a local directory: the daemon runs in this process
	state   string // the daemon's state dir
	ops     *Ops   // set by a test that wants routed ops answered
	logs    []string
	mu      sync.Mutex
}

func newFixture(t *testing.T) *fixture {
	t.Helper()
	runnertest.Leaks(t)
	state := t.TempDir()
	runnertest.InProcess(t, state, nil)
	t.Setenv(runnertest.EnvState, state)
	gitPath, err := exec.LookPath("git")
	if err != nil {
		t.Fatal(err)
	}
	f := &fixture{
		mirrors: &Mirrors{Dir: filepath.Join(t.TempDir(), "mirrors"), Git: Git{Runner: gitclient.NewExecRunner(), Path: gitPath}},
		work:    t.TempDir(),
		state:   state,
	}
	f.cl = f.desktop(t)
	f.link = &testLink{c: f.cl}
	return f
}

// desktop starts a desktop client: it registers with the runner and answers its peer streams.
func (f *fixture) desktop(t *testing.T) *client.Client {
	t.Helper()
	return runnertest.NewClient(t, runnertest.Unix(f.state), &runnertest.MemStore{}, func(c *client.Config) {
		c.Options.OnPeerStream = f.peer
	})
}

// peer answers the streams the host's runner opens: pack streams, and routed ops once f.ops is set.
func (f *fixture) peer(ctx context.Context, first proto.Message, st pack.HalfCloser) {
	f.mu.Lock()
	ops := f.ops
	f.mu.Unlock()
	if ops == nil {
		f.mirrors.ServePeer(ctx, first, st)
		return
	}
	PeerHandler(f.mirrors, ops)(ctx, first, st)
}

func (f *fixture) seeder(files Files) *Seeder {
	return &Seeder{Mirrors: f.mirrors, Link: f.link, Files: files, Interval: time.Millisecond, Log: func(l string) {
		f.mu.Lock()
		f.logs = append(f.logs, l)
		f.mu.Unlock()
	}}
}

func (f *fixture) spec(src string) SeedSpec {
	return SeedSpec{HostID: "h1", RepoID: "r1", Source: src, Base: "main", Branch: "task/x", WorkRoot: f.work, Runner: os.Args[0]}
}

func (f *fixture) log() string {
	f.mu.Lock()
	defer f.mu.Unlock()
	return strings.Join(f.logs, "\n")
}

func (f *fixture) exec() Exec { return Exec{Link: f.link, HostID: "h1"} }

func TestSeedAndFetchBack(t *testing.T) {
	f := newFixture(t)
	src := source(t, 3)
	res, err := f.seeder(nil).Seed(context.Background(), f.spec(src))
	if err != nil {
		t.Fatalf("seed: %v\nlog:\n%s", err, f.log())
	}
	if res.Bundle {
		t.Fatal("the pack stream path needs no bundle")
	}
	want := localGit(t, src, "rev-parse", "main")
	if got := localGit(t, res.Repo, "rev-parse", "main"); got != want {
		t.Fatalf("host main at %s, source at %s", got, want)
	}
	if got := localGit(t, res.Worktree, "rev-parse", "--abbrev-ref", "HEAD"); got != "task/x" {
		t.Fatalf("worktree on %q", got)
	}
	if b, err := os.ReadFile(filepath.Join(res.Worktree, "f.txt")); err != nil || string(b) != "xxx" {
		t.Fatalf("worktree content %q, %v", b, err)
	}
	for _, line := range []string{"kira-git seed: mirror:", "kira-git seed: host: fetch main", "kira-git seed: worktree:"} {
		if !strings.Contains(f.log(), line) {
			t.Errorf("seed log lacks %q:\n%s", line, f.log())
		}
	}

	// Seeding again changes nothing and still succeeds.
	if _, err := f.seeder(nil).Seed(context.Background(), f.spec(src)); err != nil {
		t.Fatalf("re-seed: %v", err)
	}

	// The agent commits in the host; the desktop fetches the branch into its mirror through
	// gitbridge and the app's bridge socket.
	ctx := context.Background()
	if _, err := f.exec().Raw(ctx, res.Worktree, []string{"commit", "-q", "--allow-empty", "-m", "agent"}, ident); err != nil {
		t.Fatal(err)
	}
	b, err := NewBridge(f.link)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = b.Close() })
	if err := f.mirrors.FetchHost(ctx, b, os.Args[0], "h1", "r1", res.Repo, "+refs/heads/task/x:refs/heads/task/x"); err != nil {
		t.Fatalf("fetch from host: %v", err)
	}
	mirror, _ := f.mirrors.Path("r1")
	if got, want := localGit(t, mirror, "log", "-1", "--format=%s", "task/x"), "agent"; got != want {
		t.Fatalf("mirror task/x tip %q, want %q", got, want)
	}
}

func TestSeedDepth(t *testing.T) {
	f := newFixture(t)
	sp := f.spec(source(t, 3))
	sp.Depth = 1
	res, err := f.seeder(nil).Seed(context.Background(), sp)
	if err != nil {
		t.Fatalf("%v\n%s", err, f.log())
	}
	if got := localGit(t, res.Repo, "rev-list", "--count", "main"); got != "1" {
		t.Fatalf("shallow seed holds %s commits, want 1", got)
	}
}

// localFiles writes into the directory the in-process daemon also sees as the host.
type localFiles struct{}

func (localFiles) Write(_ context.Context, _, p string, r io.Reader, _ int64) error {
	if err := os.MkdirAll(filepath.Dir(p), 0o755); err != nil {
		return err
	}
	f, err := os.Create(p)
	if err != nil {
		return err
	}
	defer f.Close()
	_, err = io.Copy(f, r)
	return err
}

func (localFiles) Remove(_ context.Context, _, p string) error { return os.Remove(p) }

func TestSeedBundleFallback(t *testing.T) {
	f := newFixture(t)
	src := source(t, 2)
	sp := f.spec(src)
	sp.Runner = "/nonexistent/kira-runner" // every pack-bridge start fails
	res, err := f.seeder(localFiles{}).Seed(context.Background(), sp)
	if err != nil {
		t.Fatalf("%v\n%s", err, f.log())
	}
	if !res.Bundle || !strings.Contains(f.log(), "falling back to git bundle") {
		t.Fatalf("expected the bundle fallback:\n%s", f.log())
	}
	if got, want := localGit(t, res.Repo, "rev-parse", "main"), localGit(t, src, "rev-parse", "main"); got != want {
		t.Fatalf("host main at %s, want %s", got, want)
	}
	if _, err := os.Stat(filepath.Join(f.work, "tmp", "r1.bundle")); !os.IsNotExist(err) {
		t.Fatalf("the bundle is removed after use: %v", err)
	}
	// Without a file writer the same failure is the seed's error.
	if _, err := f.seeder(nil).Seed(context.Background(), sp); err == nil || !strings.Contains(err.Error(), "host fetch") {
		t.Fatalf("no fallback without Files: %v", err)
	}
}

func TestRunnerRunsGitInHost(t *testing.T) {
	f := newFixture(t)
	res, err := f.seeder(nil).Seed(context.Background(), f.spec(source(t, 2)))
	if err != nil {
		t.Fatal(err)
	}
	r := Runner{Exec: f.exec()}
	out, err := gitclient.Run(context.Background(), r, "ignored", gitclient.Spec{Dir: res.Worktree, Args: []string{"log", "-1", "--format=%s"}, ReadOnly: true})
	if err != nil || out.ExitCode != 0 || strings.TrimSpace(string(out.Stdout)) != "c1" {
		t.Fatalf("log in host: %+v %v", out, err)
	}
	bad, err := gitclient.Run(context.Background(), r, "ignored", gitclient.Spec{Dir: res.Worktree, Args: []string{"rev-parse", "nope"}})
	if err != nil || bad.ExitCode == 0 {
		t.Fatalf("a failing git is an exit code, not an error: %+v %v", bad, err)
	}
	if _, err := r.Start(context.Background(), "", gitclient.Spec{Dir: res.Worktree, Stdin: true}); err != ErrStreamingStdin {
		t.Fatalf("streaming stdin is refused: %v", err)
	}
	if _, err := r.Start(context.Background(), "", gitclient.Spec{Dir: res.Worktree, Env: []string{"KIRA_ASKPASS_SOCK=/x"}}); err == nil {
		t.Fatal("a credential variable never reaches a host")
	}
}

func TestBridgeRefusals(t *testing.T) {
	f := newFixture(t)
	b, err := NewBridge(f.link)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = b.Close() })
	ctx := context.Background()
	mirror, err := f.mirrors.Ensure(ctx, "r1")
	if err != nil {
		t.Fatal(err)
	}
	for name, env := range map[string][]string{
		"no socket": nil,
		"bad token": {"KIRA_GITBRIDGE_SOCK=" + strings.TrimPrefix(b.Env()[0], "KIRA_GITBRIDGE_SOCK="), "KIRA_GITBRIDGE_TOKEN=nope"},
	} {
		if code := RunBridgeShim([]string{"h1", proto.ServiceUploadPack, mirror}, env, strings.NewReader(""), nopCloser{io.Discard}, io.Discard); code == 0 {
			t.Errorf("%s: the shim must fail", name)
		}
	}
	if _, err := b.URL("/bin/kira", "h 1", "/r"); err == nil {
		t.Error("a host id with a space is refused")
	}
	if _, err := b.URL("/bin/kira", "h1", "/a b"); err == nil {
		t.Error("a repo path with a space is refused")
	}
	if _, err := f.mirrors.Path("../x"); err == nil {
		t.Error("a repo id with dots is refused")
	}
}

type nopCloser struct{ io.Writer }

func (nopCloser) Close() error { return nil }
