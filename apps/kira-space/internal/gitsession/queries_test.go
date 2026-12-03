package gitsession

import (
	"context"
	"os"
	"os/exec"
	"path/filepath"
	"sync"
	"sync/atomic"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// skipWithoutGitQueries is testx.SkipWithoutGit under a package-unique name.
var skipWithoutGitQueries = testx.SkipWithoutGit

func runGitQ(t *testing.T, dir string, args ...string) {
	t.Helper()
	cmd := exec.Command("git", args...)
	cmd.Dir = dir
	cmd.Env = append(os.Environ(),
		"GIT_AUTHOR_NAME=Test", "GIT_AUTHOR_EMAIL=test@example.com",
		"GIT_COMMITTER_NAME=Test", "GIT_COMMITTER_EMAIL=test@example.com",
	)
	if out, err := cmd.CombinedOutput(); err != nil {
		t.Fatalf("git %v: %v\n%s", args, err, out)
	}
}

// newQueriesTestEntry opens repoDir on a fresh Conn/Registry over the real exec runner and returns the RepoEntry.
func newQueriesTestEntry(t *testing.T, repoDir string) *RepoEntry {
	t.Helper()
	_, entry := newTestEntry(t, ConnID("queries-test-conn"), repoDir, testEntryOpts{})
	return entry
}

func initGoToTargetRepo(t *testing.T) (dir string, rev string) {
	t.Helper()
	dir = t.TempDir()
	runGitQ(t, dir, "init", "-q", "-b", "main")
	for i := 1; i <= 5; i++ {
		if err := os.WriteFile(filepath.Join(dir, "live.txt"), []byte(lineRange(1, 5)), 0o644); err != nil {
			t.Fatalf("write: %v", err)
		}
	}
	if err := os.WriteFile(filepath.Join(dir, "live.txt"), []byte(lineRange(1, 20)), 0o644); err != nil {
		t.Fatalf("write: %v", err)
	}
	if err := os.WriteFile(filepath.Join(dir, "gone.txt"), []byte("will be deleted\n"), 0o644); err != nil {
		t.Fatalf("write: %v", err)
	}
	runGitQ(t, dir, "add", "live.txt", "gone.txt")
	runGitQ(t, dir, "commit", "-q", "-m", "base commit")
	rev = trimTrailingNL(runOutput(t, dir, "rev-parse", "HEAD"))

	runGitQ(t, dir, "rm", "-q", "gone.txt")
	runGitQ(t, dir, "commit", "-q", "-m", "delete gone.txt")
	return dir, rev
}

func lineRange(from, to int) string {
	s := ""
	for n := from; n <= to; n++ {
		s += string(rune('0'+n%10)) + "\n"
	}
	return s
}

func trimTrailingNL(s string) string {
	for len(s) > 0 && (s[len(s)-1] == '\n' || s[len(s)-1] == '\r') {
		s = s[:len(s)-1]
	}
	return s
}

func runOutput(t *testing.T, dir string, args ...string) string {
	t.Helper()
	cmd := exec.Command("git", args...)
	cmd.Dir = dir
	out, err := cmd.CombinedOutput()
	if err != nil {
		t.Fatalf("git %v: %v\n%s", args, err, out)
	}
	return string(out)
}

// A newline in `rev` reached the shared cat-file session and desynced it; an evil rev followed by an
// ordinary call proves the second call sees its own content.
func TestBlob_NewlineInRevDoesNotDesyncTheSharedSession(t *testing.T) {
	t.Parallel()
	skipWithoutGitQueries(t)
	dir := t.TempDir()
	runGitQ(t, dir, "init", "-q", "-b", "main")
	if err := os.WriteFile(filepath.Join(dir, "a.txt"), []byte("AAAA\n"), 0o644); err != nil {
		t.Fatalf("write a.txt: %v", err)
	}
	if err := os.WriteFile(filepath.Join(dir, "b.txt"), []byte("BBBB\n"), 0o644); err != nil {
		t.Fatalf("write b.txt: %v", err)
	}
	runGitQ(t, dir, "add", "a.txt", "b.txt")
	runGitQ(t, dir, "commit", "-q", "-m", "add a.txt and b.txt")
	e := newQueriesTestEntry(t, dir)
	ctx := context.Background()

	// Embedded newline in rev: only that it must not corrupt the shared session matters.
	_, _ = e.Blob(ctx, "HEAD\nHEAD", "a.txt")

	got, err := e.Blob(ctx, "HEAD", "b.txt")
	if err != nil {
		t.Fatalf("Blob(HEAD, b.txt) after the evil call: %v", err)
	}
	if got.Kind != "found" || got.Content != "BBBB\n" {
		t.Fatalf("Blob(HEAD, b.txt) after the evil call = %+v, want {Kind:found Content:\"BBBB\\n\"} "+
			"(a mismatch here means the earlier newline-in-rev call desynced the shared cat-file session)", got)
	}
}

// Live, no drift: a file on disk identical to rev's version answers hunks=nil.
func TestGoToTarget_LivePresentAndUnchanged(t *testing.T) {
	t.Parallel()
	skipWithoutGitQueries(t)
	dir, rev := initGoToTargetRepo(t)
	e := newQueriesTestEntry(t, dir)

	got, err := e.GoToTarget(context.Background(), rev, "live.txt")
	if err != nil {
		t.Fatalf("GoToTarget: %v", err)
	}
	if got.Kind != "live" {
		t.Fatalf("kind = %q, want live", got.Kind)
	}
	if got.AbsPath != filepath.Join(dir, "live.txt") {
		t.Fatalf("absPath = %q, want %q", got.AbsPath, filepath.Join(dir, "live.txt"))
	}
	if got.Hunks != nil {
		t.Fatalf("hunks = %+v, want nil (no drift since rev)", got.Hunks)
	}
}

// Drift re-map: hunks are non-nil once the checkout diverges from rev (the extension maps the caller's line across them).
func TestGoToTarget_LiveEditedAboveTheCursor(t *testing.T) {
	t.Parallel()
	skipWithoutGitQueries(t)
	dir, rev := initGoToTargetRepo(t)
	e := newQueriesTestEntry(t, dir)

	if err := os.WriteFile(filepath.Join(dir, "live.txt"), []byte("NEW1\nNEW2\n"+lineRange(1, 20)), 0o644); err != nil {
		t.Fatalf("write: %v", err)
	}

	got, err := e.GoToTarget(context.Background(), rev, "live.txt")
	if err != nil {
		t.Fatalf("GoToTarget: %v", err)
	}
	if got.Kind != "live" {
		t.Fatalf("kind = %q, want live", got.Kind)
	}
	if len(got.Hunks) == 0 {
		t.Fatal("hunks empty, want a real drift hunk for the uncommitted edit")
	}
}

// Historical: a path deleted since rev is not on disk but its blob exists at rev.
func TestGoToTarget_HistoricalPathNotOnDiskButBlobExists(t *testing.T) {
	t.Parallel()
	skipWithoutGitQueries(t)
	dir, rev := initGoToTargetRepo(t)
	e := newQueriesTestEntry(t, dir)

	got, err := e.GoToTarget(context.Background(), rev, "gone.txt")
	if err != nil {
		t.Fatalf("GoToTarget: %v", err)
	}
	if got.Kind != "historical" || got.Rev != rev || got.Path != "gone.txt" {
		t.Fatalf("got = %+v, want historical at %s:gone.txt", got, rev)
	}
}

// Historical pins a branch name to the full commit id, so a ref that later moves is never read stale.
func TestGoToTarget_HistoricalPinsBranchToCommit(t *testing.T) {
	t.Parallel()
	skipWithoutGitQueries(t)
	dir, rev := initGoToTargetRepo(t)
	runGitQ(t, dir, "branch", "cafe123", rev)
	e := newQueriesTestEntry(t, dir)

	got, err := e.GoToTarget(context.Background(), "cafe123", "gone.txt")
	if err != nil {
		t.Fatalf("GoToTarget: %v", err)
	}
	if got.Kind != "historical" || got.Rev != rev {
		t.Fatalf("got = %+v, want historical at %s", got, rev)
	}
}

// Unavailable: a path never tracked at rev and absent on disk.
func TestGoToTarget_UnavailableNeitherOnDiskNorInRevision(t *testing.T) {
	t.Parallel()
	skipWithoutGitQueries(t)
	dir, rev := initGoToTargetRepo(t)
	e := newQueriesTestEntry(t, dir)

	got, err := e.GoToTarget(context.Background(), rev, "never-existed.txt")
	if err != nil {
		t.Fatalf("GoToTarget: %v", err)
	}
	if got.Kind != "unavailable" || got.Reason != "notInRevision" {
		t.Fatalf("got = %+v, want unavailable/notInRevision", got)
	}
}

// A path escaping the worktree root is refused.
func TestGoToTarget_PathEscapingRootIsRefused(t *testing.T) {
	t.Parallel()
	skipWithoutGitQueries(t)
	dir, rev := initGoToTargetRepo(t)
	e := newQueriesTestEntry(t, dir)

	_, err := e.GoToTarget(context.Background(), rev, "../../etc/passwd")
	if err != ErrPathEscapesRoot {
		t.Fatalf("err = %v, want ErrPathEscapesRoot", err)
	}
}

func TestGoToTarget_BareRepoAlwaysTakesTheHistoricalBranch(t *testing.T) {
	t.Parallel()
	skipWithoutGitQueries(t)
	srcDir, rev := initGoToTargetRepo(t)

	bareDir := t.TempDir() + "/bare.git"
	runGitQ(t, "", "clone", "-q", "--bare", srcDir, bareDir)
	e := newQueriesTestEntry(t, bareDir)
	if !e.Summary.IsBare || e.Summary.Root != "" {
		t.Fatalf("summary = %+v, want a bare repo with an empty Root", e.Summary)
	}

	got, err := e.GoToTarget(context.Background(), rev, "live.txt")
	if err != nil {
		t.Fatalf("GoToTarget: %v", err)
	}
	if got.Kind != "historical" || got.Rev != rev || got.Path != "live.txt" {
		t.Fatalf("got = %+v, want historical (a bare repo has no checkout to be live on)", got)
	}
	if got.AbsPath != "" {
		t.Fatalf("absPath = %q, want empty — a bare repo must never join(repoId, path)", got.AbsPath)
	}
}

// Committed blame end to end on a real repo: live.txt line 1 blames to the base commit by the fixture's committer.
func TestBlameLine_Committed(t *testing.T) {
	t.Parallel()
	skipWithoutGitQueries(t)
	dir, _ := initGoToTargetRepo(t)
	e := newQueriesTestEntry(t, dir)

	line, err := e.BlameLine(context.Background(), "", "live.txt", 1)
	if err != nil {
		t.Fatalf("BlameLine: %v", err)
	}
	if line.SHA == "" || line.SHA == porcelain.UncommittedBlameSHA {
		t.Fatalf("SHA = %q, want a real committed sha", line.SHA)
	}
	if line.Author != "Test" {
		t.Fatalf("Author = %q, want %q", line.Author, "Test")
	}
	if line.Summary != "base commit" {
		t.Fatalf("Summary = %q, want %q", line.Summary, "base commit")
	}
}

// An unstaged on-disk edit blames to the all-zero sentinel, not a stale committed sha.
func TestBlameLine_UncommittedEdit(t *testing.T) {
	t.Parallel()
	skipWithoutGitQueries(t)
	dir, _ := initGoToTargetRepo(t)
	e := newQueriesTestEntry(t, dir)

	if err := os.WriteFile(filepath.Join(dir, "live.txt"), []byte("EDITED\n"+lineRange(2, 20)), 0o644); err != nil {
		t.Fatalf("write: %v", err)
	}

	line, err := e.BlameLine(context.Background(), "", "live.txt", 1)
	if err != nil {
		t.Fatalf("BlameLine: %v", err)
	}
	if line.SHA != porcelain.UncommittedBlameSHA {
		t.Fatalf("SHA = %q, want the all-zero uncommitted sentinel", line.SHA)
	}
}

func TestBlameLine_PathEscapingRootIsRefused(t *testing.T) {
	t.Parallel()
	skipWithoutGitQueries(t)
	dir, _ := initGoToTargetRepo(t)
	e := newQueriesTestEntry(t, dir)

	_, err := e.BlameLine(context.Background(), "", "../../etc/passwd", 1)
	if err != ErrPathEscapesRoot {
		t.Fatalf("err = %v, want ErrPathEscapesRoot", err)
	}
}

type refsChangeDuringFirstForEachRefRunner struct {
	gitclient.Runner
	entry   atomic.Pointer[RepoEntry]
	trigger sync.Once
}

func (r *refsChangeDuringFirstForEachRefRunner) Start(ctx context.Context, gitPath string, spec gitclient.Spec) (gitclient.Process, error) {
	if len(spec.Args) > 0 && spec.Args[0] == "for-each-ref" {
		r.trigger.Do(func() {
			if e := r.entry.Load(); e != nil {
				e.note(gitclient.SignalRefsChanged)
			}
		})
	}
	return r.Runner.Start(ctx, gitPath, spec)
}

// Regression: a Refs() read started before a ref change called refs.set() after the change cleared the
// cache, serving pre-change data until the next ref change.
func TestRefs_ConcurrentInvalidationDuringSpawnNotClobbered(t *testing.T) {
	t.Parallel()
	skipWithoutGitQueries(t)
	dir := t.TempDir()
	runGitQ(t, dir, "init", "-q", "-b", "main")
	if err := os.WriteFile(filepath.Join(dir, "f.txt"), []byte("1\n"), 0o644); err != nil {
		t.Fatalf("write: %v", err)
	}
	runGitQ(t, dir, "add", "f.txt")
	runGitQ(t, dir, "commit", "-q", "-m", "c1")

	runner := &refsChangeDuringFirstForEachRefRunner{Runner: gitclient.NewExecRunner()}
	_, entry := newTestEntry(t, ConnID("f10-test-conn"), dir, testEntryOpts{runner: runner})
	runner.entry.Store(entry)

	ctx := context.Background()
	if _, err := entry.Refs(ctx); err != nil {
		t.Fatalf("Refs (first, triggers the mid-flight refsChanged): %v", err)
	}

	// Refs' pre-change result must not overwrite the clear the mid-spawn refsChanged made.
	if _, ok := entry.refs.get(); ok {
		t.Fatal("refs cache holds a value after a concurrent refsChanged invalidated it mid-spawn -- the in-flight read's own stale result clobbered the clear")
	}
}
