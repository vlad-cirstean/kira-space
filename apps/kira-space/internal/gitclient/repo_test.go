package gitclient

import (
	"bytes"
	"context"
	"errors"
	"os"
	"os/exec"
	"path/filepath"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"
)

// --- Repo.Write / Repo.Read: ordering, bounded concurrency, cancellation ----------------------
// CLAUDE.md's own bar for a dedicated unit test ("concurrency: ordering, backpressure,
// cancellation, races") is exactly what this section is for.

func newTestRepo() *Repo {
	return NewRepo(RepoSummary{RepoID: "test"}, &fakeRunner{}, "/usr/bin/git")
}

func TestRepo_WriteSerialises(t *testing.T) {
	r := newTestRepo()
	var active int32
	var maxActive int32
	var wg sync.WaitGroup

	for i := 0; i < 8; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			_ = r.Write(context.Background(), func(context.Context) error {
				n := atomic.AddInt32(&active, 1)
				for {
					m := atomic.LoadInt32(&maxActive)
					if n <= m || atomic.CompareAndSwapInt32(&maxActive, m, n) {
						break
					}
				}
				time.Sleep(2 * time.Millisecond)
				atomic.AddInt32(&active, -1)
				return nil
			})
		}()
	}
	wg.Wait()

	if maxActive != 1 {
		t.Fatalf("max concurrent Write executions = %d, want 1", maxActive)
	}
}

// TestRepo_WriteQueuesWithoutLossOrOverlap: N concurrent Writes queued behind one already in
// flight all eventually run, exactly once each, never overlapping. Strict FIFO order is
// deliberately not asserted (Repo's own doc comment on why: a broadcast-and-recheck gate, not a
// single ordered channel, is what avoids the N-token deadlock a naive "Write grabs every Read slot"
// design would have).
func TestRepo_WriteQueuesWithoutLossOrOverlap(t *testing.T) {
	r := newTestRepo()
	const n = 20
	var overlap int32
	var inFlight int32
	var completed int32
	var wg sync.WaitGroup

	for i := 0; i < n; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			_ = r.Write(context.Background(), func(context.Context) error {
				if atomic.AddInt32(&inFlight, 1) > 1 {
					atomic.StoreInt32(&overlap, 1)
				}
				time.Sleep(time.Millisecond)
				atomic.AddInt32(&inFlight, -1)
				atomic.AddInt32(&completed, 1)
				return nil
			})
		}()
	}
	wg.Wait()

	if overlap != 0 {
		t.Fatal("two Write executions overlapped")
	}
	if completed != n {
		t.Fatalf("completed = %d, want %d (every Write must run exactly once)", completed, n)
	}
}

func TestRepo_ReadBoundsConcurrency(t *testing.T) {
	r := newTestRepo()
	var active int32
	var maxActive int32
	var wg sync.WaitGroup

	for i := 0; i < maxConcurrentReads*3; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			_ = r.Read(context.Background(), func(context.Context) error {
				n := atomic.AddInt32(&active, 1)
				for {
					m := atomic.LoadInt32(&maxActive)
					if n <= m || atomic.CompareAndSwapInt32(&maxActive, m, n) {
						break
					}
				}
				time.Sleep(3 * time.Millisecond)
				atomic.AddInt32(&active, -1)
				return nil
			})
		}()
	}
	wg.Wait()

	if maxActive > maxConcurrentReads {
		t.Fatalf("max concurrent Read executions = %d, want <= %d", maxActive, maxConcurrentReads)
	}
	if maxActive < 2 {
		t.Fatalf("max concurrent Read executions = %d, want > 1 (reads should overlap)", maxActive)
	}
}

// TestRepo_PendingWriteBlocksNewReadAdmission is the regression guard: before it, Read's own
// admission check was only !writing && readers < maxConcurrentReads, so a steady stream of new,
// overlapping Reads — one finishing and another starting continuously, never letting readers hit
// zero all at once — could keep a Write waiting forever. Tested at the state level (deterministic,
// not a wall-clock race against goroutine scheduling): once a Write is registered as pending, a
// brand-new Read must queue behind it even though a read slot is still free, not sneak in ahead of
// it.
func TestRepo_PendingWriteBlocksNewReadAdmission(t *testing.T) {
	r := newTestRepo()

	// Hold one Read open so the Write below has something to wait for.
	readHolding := make(chan struct{})
	readRelease := make(chan struct{})
	go func() {
		_ = r.Read(context.Background(), func(context.Context) error {
			close(readHolding)
			<-readRelease
			return nil
		})
	}()
	<-readHolding

	writeDone := make(chan error, 1)
	go func() {
		writeDone <- r.Write(context.Background(), func(context.Context) error { return nil })
	}()
	// No synchronous signal for "the Write is now pending" — a short, generous sleep is the
	// simplest wait for that goroutine to reach its own blocking wait loop.
	time.Sleep(50 * time.Millisecond)

	// F17: a NEW Read must be refused admission (blocked) while that Write is pending, even
	// though a read slot is still free under maxConcurrentReads.
	newReadAdmitted := make(chan struct{})
	go func() {
		_ = r.Read(context.Background(), func(context.Context) error {
			close(newReadAdmitted)
			return nil
		})
	}()

	select {
	case <-newReadAdmitted:
		t.Fatal("a new Read was admitted while a Write was pending — it should have queued behind the Write instead")
	case <-time.After(150 * time.Millisecond):
		// Expected: still blocked.
	}

	// Release the original Read — the pending Write must proceed, and only afterward the new Read.
	close(readRelease)
	select {
	case err := <-writeDone:
		if err != nil {
			t.Fatalf("Write: %v", err)
		}
	case <-time.After(2 * time.Second):
		t.Fatal("Write never completed after the blocking Read released")
	}
	select {
	case <-newReadAdmitted:
	case <-time.After(2 * time.Second):
		t.Fatal("the queued Read never got admitted after the Write completed")
	}
}

func TestRepo_WriteCancelledWhileQueued(t *testing.T) {
	r := newTestRepo()
	// Hold the gate open with a real in-flight Write so the next one genuinely has to queue.
	holding := make(chan struct{})
	release := make(chan struct{})
	go func() {
		_ = r.Write(context.Background(), func(context.Context) error {
			close(holding)
			<-release
			return nil
		})
	}()
	<-holding
	defer close(release)

	ctx, cancel := context.WithCancel(context.Background())
	cancel()

	err := r.Write(ctx, func(context.Context) error {
		t.Fatal("fn must not run when ctx was already cancelled before access was granted")
		return nil
	})
	if !errors.Is(err, ErrCancelled) {
		t.Fatalf("err = %v, want ErrCancelled", err)
	}
}

func TestRepo_ReadAndWriteAreMutuallyExclusive(t *testing.T) {
	r := newTestRepo()
	var readActive, writeActive int32
	var overlapped int32
	var wg sync.WaitGroup

	wg.Add(1)
	go func() {
		defer wg.Done()
		_ = r.Write(context.Background(), func(context.Context) error {
			atomic.StoreInt32(&writeActive, 1)
			if atomic.LoadInt32(&readActive) == 1 {
				atomic.StoreInt32(&overlapped, 1)
			}
			time.Sleep(5 * time.Millisecond)
			atomic.StoreInt32(&writeActive, 0)
			return nil
		})
	}()
	time.Sleep(1 * time.Millisecond) // let the Write above claim the token first.
	wg.Add(1)
	go func() {
		defer wg.Done()
		_ = r.Read(context.Background(), func(context.Context) error {
			atomic.StoreInt32(&readActive, 1)
			if atomic.LoadInt32(&writeActive) == 1 {
				atomic.StoreInt32(&overlapped, 1)
			}
			atomic.StoreInt32(&readActive, 0)
			return nil
		})
	}()
	wg.Wait()

	if overlapped == 1 {
		t.Fatal("a Read and a Write observed each other active at the same time")
	}
}

// Registry's own tests moved to gitsession/registry_test.go, rewritten around Acquire (D18) —
// gitclient.Registry no longer exists; refcounted lifecycle is gitsession's job now.

// --- Identify() against a real repository --------------------------------------------------
// Skipped when no git is on PATH — this package's own binary discovery is exercised elsewhere
// (discovery_test.go, entirely faked); this is the one place a real `git init`-produced repo
// proves rev-parse's own output is read correctly.

func requireRealGit(t *testing.T) string {
	t.Helper()
	path, err := exec.LookPath("git")
	if err != nil {
		t.Skip("no git on PATH in this environment")
	}
	return path
}

func runGit(t *testing.T, dir string, args ...string) string {
	t.Helper()
	gitPath := requireRealGit(t)
	cmd := exec.Command(gitPath, args...)
	cmd.Dir = dir
	cmd.Env = append(os.Environ(), "GIT_TERMINAL_PROMPT=0",
		"GIT_AUTHOR_NAME=Test", "GIT_AUTHOR_EMAIL=test@example.com",
		"GIT_COMMITTER_NAME=Test", "GIT_COMMITTER_EMAIL=test@example.com")
	var out bytes.Buffer
	cmd.Stdout = &out
	cmd.Stderr = &out
	if err := cmd.Run(); err != nil {
		t.Fatalf("git %v: %v\n%s", args, err, out.String())
	}
	return out.String()
}

func initFixtureRepo(t *testing.T) string {
	t.Helper()
	requireRealGit(t)
	dir := t.TempDir()
	runGit(t, dir, "init", "-q", "-b", "main")
	if err := os.WriteFile(filepath.Join(dir, "README.md"), []byte("hello\n"), 0o644); err != nil {
		t.Fatalf("write README: %v", err)
	}
	runGit(t, dir, "add", "README.md")
	runGit(t, dir, "commit", "-q", "-m", "initial commit")
	return dir
}

func TestIdentify_OrdinaryRepoOnBranch(t *testing.T) {
	dir := initFixtureRepo(t)
	gitPath := requireRealGit(t)

	summary, err := Identify(context.Background(), NewExecRunner(), gitPath, dir)
	if err != nil {
		t.Fatalf("identify: %v", err)
	}
	if summary.IsBare {
		t.Error("IsBare = true, want false")
	}
	if summary.IsLinkedWorktree {
		t.Error("IsLinkedWorktree = true, want false")
	}
	realDir, err := filepath.EvalSymlinks(dir)
	if err != nil {
		t.Fatalf("EvalSymlinks: %v", err)
	}
	if summary.Root != realDir {
		t.Errorf("Root = %q, want %q", summary.Root, realDir)
	}
	if summary.GitDir != filepath.Join(realDir, ".git") {
		t.Errorf("GitDir = %q, want %s/.git", summary.GitDir, realDir)
	}
	if summary.CommonDir != summary.GitDir {
		t.Errorf("CommonDir = %q, want it to equal GitDir for the main worktree", summary.CommonDir)
	}
	if summary.Head.Kind != "branch" || summary.Head.Name != "main" {
		t.Errorf("Head = %+v, want {branch main}", summary.Head)
	}
	if summary.RepoID != summary.Root {
		t.Errorf("RepoID = %q, want it to equal Root for a non-bare repo (D7)", summary.RepoID)
	}
}

func TestIdentify_UnbornBranch(t *testing.T) {
	gitPath := requireRealGit(t)
	dir := t.TempDir()
	runGit(t, dir, "init", "-q", "-b", "main")

	summary, err := Identify(context.Background(), NewExecRunner(), gitPath, dir)
	if err != nil {
		t.Fatalf("identify: %v", err)
	}
	if summary.Head.Kind != "unborn" || summary.Head.Name != "main" {
		t.Errorf("Head = %+v, want {unborn main}", summary.Head)
	}
}

func TestIdentify_DetachedHead(t *testing.T) {
	dir := initFixtureRepo(t)
	gitPath := requireRealGit(t)
	sha := strings.TrimSpace(runGit(t, dir, "rev-parse", "HEAD"))
	runGit(t, dir, "checkout", "-q", "--detach", sha)

	summary, err := Identify(context.Background(), NewExecRunner(), gitPath, dir)
	if err != nil {
		t.Fatalf("identify: %v", err)
	}
	if summary.Head.Kind != "detached" || summary.Head.SHA != sha {
		t.Errorf("Head = %+v, want {detached %s}", summary.Head, sha)
	}
}

// TestIdentify_BranchNameSharedWithATag is the regression guard: `symbolic-ref --short`
// shortens AMBIGUOUSLY when a tag shares the current branch's own name, returning "heads/<b>"
// instead of "<b>" (verified against real git 2.43) — desyncing every later comparison against
// status/refs.list's own plain "<b>" answer (gitsession's own pull lookups among
// them). ResolveHead now reads the plain, unshortened symbolic-ref and strips "refs/heads/" itself.
func TestIdentify_BranchNameSharedWithATag(t *testing.T) {
	dir := initFixtureRepo(t)
	gitPath := requireRealGit(t)
	runGit(t, dir, "tag", "main") // a tag with the SAME name as the checked-out branch.

	summary, err := Identify(context.Background(), NewExecRunner(), gitPath, dir)
	if err != nil {
		t.Fatalf("identify: %v", err)
	}
	if summary.Head.Kind != "branch" || summary.Head.Name != "main" {
		t.Errorf("Head = %+v, want {branch main} (not \"heads/main\")", summary.Head)
	}
}

func TestIdentify_BareRepo(t *testing.T) {
	gitPath := requireRealGit(t)
	dir := t.TempDir()
	runGit(t, dir, "init", "-q", "--bare", "-b", "main")

	summary, err := Identify(context.Background(), NewExecRunner(), gitPath, dir)
	if err != nil {
		t.Fatalf("identify: %v", err)
	}
	if !summary.IsBare {
		t.Error("IsBare = false, want true")
	}
	if summary.Root != "" {
		t.Errorf("Root = %q, want empty for a bare repo", summary.Root)
	}
	if summary.IsLinkedWorktree {
		t.Error("IsLinkedWorktree = true, want false for a bare repo")
	}
	if summary.RepoID != summary.GitDir {
		t.Errorf("RepoID = %q, want it to equal GitDir for a bare repo (D7 — no Root to key on)", summary.RepoID)
	}
}

func TestIdentify_LinkedWorktree(t *testing.T) {
	dir := initFixtureRepo(t)
	gitPath := requireRealGit(t)
	wtDir := filepath.Join(t.TempDir(), "linked")
	runGit(t, dir, "worktree", "add", "-q", "-b", "feature", wtDir)

	summary, err := Identify(context.Background(), NewExecRunner(), gitPath, wtDir)
	if err != nil {
		t.Fatalf("identify: %v", err)
	}
	if !summary.IsLinkedWorktree {
		t.Error("IsLinkedWorktree = false, want true")
	}
	if summary.GitDir == summary.CommonDir {
		t.Error("GitDir == CommonDir, want them to differ for a linked worktree")
	}
	mainRealDir, err := filepath.EvalSymlinks(dir)
	if err != nil {
		t.Fatalf("EvalSymlinks: %v", err)
	}
	if summary.CommonDir != filepath.Join(mainRealDir, ".git") {
		t.Errorf("CommonDir = %q, want the main worktree's .git", summary.CommonDir)
	}
	if summary.RepoID != summary.Root {
		t.Errorf("RepoID = %q, want it to equal Root (D7)", summary.RepoID)
	}
	mainSummary, err := Identify(context.Background(), NewExecRunner(), gitPath, dir)
	if err != nil {
		t.Fatalf("identify main worktree: %v", err)
	}
	if summary.RepoID == mainSummary.RepoID {
		t.Error("linked worktree's RepoID collides with the main worktree's — must stay unique per worktree")
	}
}

func TestIdentify_NotARepository(t *testing.T) {
	gitPath := requireRealGit(t)
	dir := t.TempDir() // not initialised as a repo at all.

	_, err := Identify(context.Background(), NewExecRunner(), gitPath, dir)
	kind, ok := KindOf(err)
	if !ok || kind != KindNotARepository {
		t.Fatalf("KindOf(err) = (%v, %v), want (%v, true)", kind, ok, KindNotARepository)
	}
}

// Client.OpenRepo/CloseRepo no longer exist (D18): repo lifecycle is gitrpc+gitsession's job now.
// The equivalent behaviour (gitUnavailable short-circuit, ok, notARepository) is proven end to end
// by the gitflow flow tests.

// --- G27 D5a: Identify normalizes Root/GitDir/CommonDir (and therefore RepoID) to NFC ----------

// argvScriptedRunner scripts a distinct Result per rev-parse/symbolic-ref invocation, keyed on the
// joined Args — Identify makes several rev-parse calls in sequence (is-bare-repository, the two
// absolute-dir queries, show-toplevel, and ResolveHead's own symbolic-ref/rev-parse pair), each
// needing different scripted output, which the single-Result fakeRunner in discovery_test.go
// cannot express.
type argvScriptedRunner struct {
	byArgs map[string]Result
}

func (r *argvScriptedRunner) Start(_ context.Context, _ string, spec Spec) (Process, error) {
	key := strings.Join(spec.Args, " ")
	res, ok := r.byArgs[key]
	if !ok {
		panic("argvScriptedRunner: no scripted result for " + key)
	}
	return &fakeProcess{result: res}, nil
}

func TestIdentify_DecomposedRevParseOutputComposesEverything(t *testing.T) {
	// The "e" + U+0301 COMBINING ACUTE ACCENT spelling of "é" (P3), used throughout so the fake
	// rev-parse output looks like what an NFD-producing filesystem would actually hand back.
	decomposedE := string([]byte{0x65, 0xcc, 0x81})
	composedE := string([]byte{0xc3, 0xa9})

	decomposedRoot := "/Users/Jos" + decomposedE + "/dev/caf" + decomposedE
	composedRoot := "/Users/Jos" + composedE + "/dev/caf" + composedE
	decomposedGitDir := decomposedRoot + "/.git"
	composedGitDir := composedRoot + "/.git"

	runner := &argvScriptedRunner{byArgs: map[string]Result{
		"rev-parse --is-bare-repository":                      {Stdout: []byte("false\n")},
		"rev-parse --path-format=absolute --absolute-git-dir": {Stdout: []byte(decomposedGitDir + "\n")},
		"rev-parse --path-format=absolute --git-common-dir":   {Stdout: []byte(decomposedGitDir + "\n")},
		"rev-parse --show-toplevel":                           {Stdout: []byte(decomposedRoot + "\n")},
		"symbolic-ref -q HEAD":                                {Stdout: []byte("refs/heads/main\n"), ExitCode: 0},
		"rev-parse -q --verify HEAD":                          {Stdout: []byte("deadbeef\n"), ExitCode: 0},
	}}

	summary, err := Identify(context.Background(), runner, "/usr/bin/git", decomposedRoot)
	if err != nil {
		t.Fatalf("Identify: %v", err)
	}
	if summary.Root != composedRoot {
		t.Errorf("Root = %q, want composed %q", summary.Root, composedRoot)
	}
	if summary.GitDir != composedGitDir {
		t.Errorf("GitDir = %q, want composed %q", summary.GitDir, composedGitDir)
	}
	if summary.CommonDir != composedGitDir {
		t.Errorf("CommonDir = %q, want composed %q", summary.CommonDir, composedGitDir)
	}
	if summary.RepoID != composedRoot {
		t.Errorf("RepoID = %q, want composed %q", summary.RepoID, composedRoot)
	}
	// GitDir == CommonDir here (a main, non-linked worktree) — IsLinkedWorktree's own
	// gitDir != commonDir comparison must still land on "not linked" once both are composed the
	// same way, not "linked" because one composed and the other didn't.
	if summary.IsLinkedWorktree {
		t.Error("IsLinkedWorktree = true, want false — GitDir and CommonDir compose to the same string")
	}
}
