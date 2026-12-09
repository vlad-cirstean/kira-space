package runnertest

import (
	"bytes"
	"context"
	crand "crypto/rand"
	"errors"
	"fmt"
	"math/rand/v2"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/pack"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

var gitIdent = []string{
	"GIT_AUTHOR_NAME=t", "GIT_AUTHOR_EMAIL=t@t", "GIT_COMMITTER_NAME=t", "GIT_COMMITTER_EMAIL=t@t",
}

// git runs git on this machine and fails the test on a non-zero exit.
func git(t testing.TB, dir string, args ...string) string {
	t.Helper()
	out, err := gitErr(dir, nil, args...)
	if err != nil {
		t.Fatalf("git %v: %v\n%s", args, err, out)
	}
	return strings.TrimSpace(out)
}

func gitErr(dir string, env []string, args ...string) (string, error) {
	cmd := exec.Command("git", args...)
	cmd.Dir = dir
	cmd.Env = append(append(os.Environ(), gitIdent...), env...)
	out, err := cmd.CombinedOutput()
	return string(out), err
}

// newRepo makes a repository on branch main with one commit holding kb KiB of random bytes, so its
// pack is that large.
func newRepo(t testing.TB, kb int) string {
	t.Helper()
	dir := t.TempDir()
	git(t, dir, "init", "-q", "-b", "main")
	blob := make([]byte, kb<<10)
	_, _ = crand.Read(blob)
	if err := os.WriteFile(filepath.Join(dir, "data.bin"), blob, 0o644); err != nil {
		t.Fatal(err)
	}
	git(t, dir, "add", ".")
	git(t, dir, "commit", "-q", "-m", "one")
	return dir
}

func bareRepo(t testing.TB) string {
	t.Helper()
	dir := t.TempDir()
	git(t, dir, "init", "-q", "--bare", "-b", "main")
	return dir
}

// packFixture is a daemon in this process and the desktop side of it.
type packFixture struct {
	state string
	conn  *client.Client
	repos map[string]string // desktop repo id -> path
	mu    sync.Mutex
}

func newPackFixture(t *testing.T) *packFixture {
	t.Helper()
	Leaks(t)
	f := &packFixture{state: t.TempDir(), repos: map[string]string{}}
	InProcess(t, f.state, nil)
	t.Setenv(EnvState, f.state) // pack-bridge, started by the daemon's git, finds it here
	f.conn = NewClient(t, Unix(f.state), &MemStore{}, func(c *client.Config) {
		c.Options.OnPeerStream = func(ctx context.Context, first proto.Message, st pack.HalfCloser) {
			m, ok := first.(*proto.PackStream)
			if !ok {
				return
			}
			f.mu.Lock()
			dir, known := f.repos[m.Repo]
			f.mu.Unlock()
			if !known {
				_ = proto.WriteFrame(st, &proto.Error{Code: proto.CodeNoSession, Message: "unknown repo " + m.Repo})
				return
			}
			_ = client.ServePack(ctx, m, st, dir)
		}
	})
	return f
}

func (f *packFixture) link(t *testing.T) *client.Conn {
	t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	c, err := f.conn.Wait(ctx)
	if err != nil {
		t.Fatal(err)
	}
	return c
}

// hostGit runs git on the runner host through the link.
func (f *packFixture) hostGit(t *testing.T, dir string, args ...string) *proto.GitResult {
	t.Helper()
	ctx, cancel := context.WithTimeout(context.Background(), 60*time.Second)
	defer cancel()
	res, err := f.link(t).GitExec(ctx, proto.GitExec{Dir: dir, Args: args, Env: gitIdent})
	if err != nil {
		t.Fatalf("git exec %v: %v", args, err)
	}
	return res
}

// hostURL is the ext:: URL a desktop git uses to reach repo on the host through the daemon.
func (f *packFixture) hostURL(repo string) string {
	return fmt.Sprintf("ext::%s %s %s %%S %s", os.Args[0], PackClientArg, f.state, repo)
}

// desktopURL is the ext:: URL a host git uses to reach desktop repo id.
func desktopURL(id string) string {
	return fmt.Sprintf("ext::%s pack-bridge %%S desktop:%s", os.Args[0], id)
}

func TestGitExec(t *testing.T) {
	f := newPackFixture(t)
	repo := newRepo(t, 2)
	if res := f.hostGit(t, repo, "log", "--format=%s"); res.Code != 0 || strings.TrimSpace(string(res.Stdout)) != "one" {
		t.Fatalf("log: %+v", res)
	}
	res := f.hostGit(t, repo, "checkout", "no-such-branch")
	if res.Code == 0 || !strings.Contains(string(res.Stderr), "no-such-branch") {
		t.Fatalf("a failing git reports its status and stderr: %+v", res)
	}
	big := newRepo(t, 800)
	if res := f.hostGit(t, big, "show", "HEAD:data.bin"); !res.Truncated || len(res.Stdout) != proto.MaxGitStdout {
		t.Fatalf("output past the cap is cut and flagged: truncated=%t len=%d", res.Truncated, len(res.Stdout))
	}
	ctx := context.Background()
	for name, spec := range map[string]proto.GitExec{
		"relative dir": {Dir: "x", Args: []string{"status"}},
		"missing dir":  {Dir: filepath.Join(repo, "none"), Args: []string{"status"}},
		"no args":      {Dir: repo},
		"foreign env":  {Dir: repo, Args: []string{"status"}, Env: []string{"PATH=/x"}},
		"oversize":     {Dir: repo, Args: []string{"status"}, Stdin: make([]byte, proto.MaxGitStdin+1)},
	} {
		var perr *proto.Error
		if _, err := f.link(t).GitExec(ctx, spec); !errors.As(err, &perr) || perr.Code != proto.CodeBadRequest {
			t.Errorf("%s: want a badRequest refusal, got %v", name, err)
		}
	}
}

// fetchHost fetches main of host repo into the desktop mirror over a pack stream.
func (f *packFixture) fetchHost(mirror, hostRepo string, env ...string) (string, error) {
	return gitErr(mirror, env, "-c", "protocol.ext.allow=always", "fetch", f.hostURL(hostRepo), "+refs/heads/main:refs/heads/main")
}

func TestPackBothWays(t *testing.T) {
	f := newPackFixture(t)
	hostRepo := newRepo(t, 64)
	mirror := bareRepo(t)
	if out, err := f.fetchHost(mirror, hostRepo); err != nil {
		t.Fatalf("desktop fetch from host: %v\n%s", err, out)
	}
	want := git(t, hostRepo, "rev-parse", "main")
	if got := git(t, mirror, "rev-parse", "main"); got != want {
		t.Fatalf("mirror at %s, host at %s", got, want)
	}

	// Host pulls a new desktop commit through a reverse stream.
	desktop := newRepo(t, 32)
	f.mu.Lock()
	f.repos["r1"] = desktop
	f.mu.Unlock()
	hostBare := bareRepo(t)
	res := f.hostGit(t, hostBare, "-c", "protocol.ext.allow=always", "fetch", desktopURL("r1"), "+refs/heads/main:refs/heads/main")
	if res.Code != 0 {
		t.Fatalf("host fetch from desktop: %s", res.Stderr)
	}
	if got, want := git(t, hostBare, "rev-parse", "main"), git(t, desktop, "rev-parse", "main"); got != want {
		t.Fatalf("host at %s, desktop at %s", got, want)
	}
	git(t, hostBare, "fsck", "--strict")

	// receive-pack: desktop pushes into the host repo.
	git(t, desktop, "commit", "-q", "--allow-empty", "-m", "two")
	if out, err := gitErr(desktop, nil, "-c", "protocol.ext.allow=always", "push", f.hostURL(hostBare), "main:refs/heads/pushed"); err != nil {
		t.Fatalf("push over pack stream: %v\n%s", err, out)
	}
	if got, want := git(t, hostBare, "rev-parse", "pushed"), git(t, desktop, "rev-parse", "main"); got != want {
		t.Fatalf("pushed ref %s, want %s", got, want)
	}
}

func TestPackRefusals(t *testing.T) {
	f := newPackFixture(t)
	ctx := context.Background()
	var perr *proto.Error
	if _, err := f.link(t).PackStream(ctx, "git-shell", t.TempDir(), ""); !errors.As(err, &perr) || perr.Code != proto.CodeBadRequest {
		t.Errorf("an unlisted service is refused: %v", err)
	}
	if _, err := f.link(t).PackStream(ctx, proto.ServiceUploadPack, t.TempDir(), ""); !errors.As(err, &perr) || perr.Code != proto.CodeBadRequest {
		t.Errorf("a directory that is no repository is refused: %v", err)
	}
	if _, err := f.link(t).PackStream(ctx, proto.ServiceUploadPack, "rel", ""); !errors.As(err, &perr) {
		t.Errorf("a relative repo is refused: %v", err)
	}
	if _, err := f.link(t).PackStream(ctx, proto.ServiceUploadPack, newRepo(t, 1), "bad value!"); !errors.As(err, &perr) {
		t.Errorf("a malformed protocol value is refused: %v", err)
	}
	// A host cannot push into a desktop repo: only upload-pack is served on a reverse stream.
	desktop := newRepo(t, 2)
	f.mu.Lock()
	f.repos["r2"] = desktop
	f.mu.Unlock()
	hostSrc := newRepo(t, 2)
	res := f.hostGit(t, hostSrc, "-c", "protocol.ext.allow=always", "push", desktopURL("r2"), "main:refs/heads/injected")
	if res.Code == 0 {
		t.Errorf("a host push to the desktop must fail: %+v", res)
	}
	if out, err := gitErr(desktop, nil, "rev-parse", "--verify", "-q", "refs/heads/injected"); err == nil {
		t.Errorf("the host's push created a ref in the desktop repo: %s", out)
	}
	// An unknown desktop id comes back through the daemon's bridge as the desktop's error.
	res = f.hostGit(t, bareRepo(t), "-c", "protocol.ext.allow=always", "fetch", desktopURL("nope"), "+refs/heads/main:refs/heads/main")
	if res.Code == 0 || !strings.Contains(string(res.Stderr), "unknown repo nope") {
		t.Errorf("unknown desktop repo: %+v", res)
	}
}

func TestBridgeDesktopOffline(t *testing.T) {
	Leaks(t)
	state := t.TempDir()
	InProcess(t, state, nil)
	t.Setenv(EnvState, state)
	c := NewClient(t, Unix(state), &MemStore{}, nil) // no peer role: the daemon has no desktop
	ctx, cancel := context.WithTimeout(context.Background(), 20*time.Second)
	defer cancel()
	conn, err := c.Wait(ctx)
	if err != nil {
		t.Fatal(err)
	}
	res, err := conn.GitExec(ctx, proto.GitExec{Dir: bareRepo(t), Args: []string{"-c", "protocol.ext.allow=always", "fetch", desktopURL("r1")}})
	if err != nil {
		t.Fatal(err)
	}
	if res.Code == 0 || !strings.Contains(string(res.Stderr), "desktop offline") {
		t.Fatalf("a bridge without a desktop says so: %+v", res)
	}
}

// TestPackInterrupted cuts the pack stream at a seeded byte offset. The fetch fails without moving
// a ref, a repeat over a clean link finishes, and the mirror passes fsck.
func TestPackInterrupted(t *testing.T) {
	f := newPackFixture(t)
	hostRepo := newRepo(t, 512)
	Some(t, 6, func(t *testing.T, r *rand.Rand) {
		mirror := bareRepo(t)
		cut := 200 + r.IntN(300<<10)
		if out, err := f.fetchHost(mirror, hostRepo, fmt.Sprintf("%s=%d", EnvPackCut, cut)); err == nil {
			t.Fatalf("a cut at %d bytes must fail the fetch:\n%s", cut, out)
		}
		if out, err := gitErr(mirror, nil, "rev-parse", "--verify", "-q", "refs/heads/main"); err == nil {
			t.Fatalf("a failed fetch moved a ref: %s", out)
		}
		if out, err := f.fetchHost(mirror, hostRepo); err != nil {
			t.Fatalf("repeat fetch: %v\n%s", err, out)
		}
		if git(t, mirror, "rev-parse", "main") != git(t, hostRepo, "rev-parse", "main") {
			t.Fatal("repeat fetch did not reach the host tip")
		}
		git(t, mirror, "fsck", "--strict")
	})
}

// TestPackResumed fails a first fetch, lets the host move on, and checks the next fetch brings the
// whole history: only missing objects cross, nothing from the failed run is needed.
func TestPackResumed(t *testing.T) {
	f := newPackFixture(t)
	hostRepo := newRepo(t, 256)
	mirror := bareRepo(t)
	if _, err := f.fetchHost(mirror, hostRepo, EnvPackCut+"=4000"); err == nil {
		t.Fatal("cut fetch must fail")
	}
	git(t, hostRepo, "commit", "-q", "--allow-empty", "-m", "two")
	if out, err := f.fetchHost(mirror, hostRepo); err != nil {
		t.Fatalf("%v\n%s", err, out)
	}
	if got := git(t, mirror, "rev-list", "--count", "main"); got != "2" {
		t.Fatalf("mirror holds %s commits, want 2", got)
	}
	// Up to date: a second fetch moves nothing and succeeds.
	if out, err := f.fetchHost(mirror, hostRepo); err != nil {
		t.Fatalf("no-op fetch: %v\n%s", err, out)
	}
}

// TestPackDuplicated runs the same fetch many times at once against one host repository and one
// mirror: every stream gets its own service process, so all finish and the mirror stays valid.
func TestPackDuplicated(t *testing.T) {
	f := newPackFixture(t)
	hostRepo := newRepo(t, 256)
	mirror := bareRepo(t)
	const n = 6
	errs := make(chan string, n)
	var wg sync.WaitGroup
	for range n {
		wg.Go(func() {
			if out, err := f.fetchHost(mirror, hostRepo); err != nil && !strings.Contains(out, "lock") {
				errs <- fmt.Sprintf("%v: %s", err, bytes.TrimSpace([]byte(out)))
			}
		})
	}
	wg.Wait()
	close(errs)
	for e := range errs {
		t.Error(e)
	}
	if out, err := f.fetchHost(mirror, hostRepo); err != nil {
		t.Fatalf("fetch after the storm: %v\n%s", err, out)
	}
	git(t, mirror, "fsck", "--strict")
}

// The daemon resolves the user environment once: a hook that git starts, and a session spawned
// without Env, find a tool only the login shell's PATH holds.
func TestGitExecUserEnv(t *testing.T) {
	Leaks(t)
	work := t.TempDir()
	tools := filepath.Join(work, "tools")
	marker := filepath.Join(work, "hook-ran")
	script := func(path, body string) {
		t.Helper()
		if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(path, []byte(body), 0o755); err != nil {
			t.Fatal(err)
		}
	}
	script(filepath.Join(tools, "hooktool"), "#!/bin/sh\nif [ -e \"$PWD/.block\" ]; then echo 'pre-commit blocked by hooktool' >&2; exit 1; fi\ntouch "+marker+"\n")
	fakesh := filepath.Join(work, "fakesh")
	script(fakesh, "#!/bin/sh\nPATH=\""+tools+":$PATH\"; export PATH\nexec /bin/sh -c \"$4\"\n")
	base := append(os.Environ(), "SHELL="+fakesh, "HOME="+work)

	state := t.TempDir()
	InProcess(t, state, func(c *daemon.ServerConfig) {
		c.UserEnv = loginshell.NewUserEnv(loginshell.UserEnvOptions{Probe: true, Base: func() []string { return base }})
	})
	conn := NewClient(t, Unix(state), &MemStore{}, nil)
	ctx, cancel := context.WithTimeout(context.Background(), 60*time.Second)
	defer cancel()
	link, err := conn.Wait(ctx)
	if err != nil {
		t.Fatal(err)
	}

	repo := newRepo(t, 1)
	hooks := filepath.Join(work, "hooks")
	script(filepath.Join(hooks, "pre-commit"), "#!/usr/bin/env sh\nexec hooktool\n")
	git(t, repo, "config", "core.hooksPath", hooks)
	commit := func(msg string) *proto.GitResult {
		t.Helper()
		if err := os.WriteFile(filepath.Join(repo, msg), []byte(msg), 0o644); err != nil {
			t.Fatal(err)
		}
		git(t, repo, "add", msg)
		res, err := link.GitExec(ctx, proto.GitExec{Dir: repo, Args: []string{"commit", "-q", "-m", msg}, Env: gitIdent})
		if err != nil {
			t.Fatalf("git exec commit: %v", err)
		}
		return res
	}

	if res := commit("a"); res.Code != 0 {
		t.Fatalf("commit exit %d: %s", res.Code, res.Stderr)
	}
	if _, err := os.Stat(marker); err != nil {
		t.Fatalf("hook did not find hooktool on the login PATH: %v", err)
	}

	if err := os.WriteFile(filepath.Join(repo, ".block"), nil, 0o644); err != nil {
		t.Fatal(err)
	}
	res := commit("b")
	if res.Code != 1 || !strings.Contains(string(res.Stderr), "pre-commit blocked by hooktool") {
		t.Fatalf("blocked commit = exit %d, stderr %q", res.Code, res.Stderr)
	}

	t.Run("session without Env gets the user env", func(t *testing.T) {
		out := filepath.Join(work, "where")
		if _, err := conn.Start(ctx, PipeSpec("env1", "command -v hooktool > "+out)); err != nil {
			t.Fatal(err)
		}
		s, err := conn.Open("env1", &Ledger{})
		if err != nil {
			t.Fatal(err)
		}
		WaitFor(t, 20*time.Second, "session to end", func() bool { return done(s) })
		got, err := os.ReadFile(out)
		if err != nil || strings.TrimSpace(string(got)) != filepath.Join(tools, "hooktool") {
			t.Fatalf("command -v hooktool = %q (%v), want it under %s", got, err, tools)
		}
	})
}
