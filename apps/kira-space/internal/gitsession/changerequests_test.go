package gitsession

import (
	"context"
	"path/filepath"
	"strconv"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/cliprobe"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost/github"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
)

// githubRemoteRunner wraps identifyRunner (registry_test.go, same package) so a fake-git repo also
// answers `git remote get-url origin` — the ONE git spawn G24 D15 ever needs — with a stubbed
// GitHub URL, with no filesystem behind it.
type githubRemoteRunner struct{ url string }

func (r githubRemoteRunner) Start(ctx context.Context, path string, spec gitclient.Spec) (gitclient.Process, error) {
	if len(spec.Args) >= 2 && spec.Args[0] == "remote" && spec.Args[1] == "get-url" {
		return &fakeProcess{stdout: []byte(r.url + "\n")}, nil
	}
	return identifyRunner{}.Start(ctx, path, spec)
}

// fakeGhLocator/fakeGhRunner/fakeGhClock are this file's own minimal stand-ins for githost/github's own
// cliprobe.Locator/Runner/Clock (F13: no real `gh` anywhere) — deliberately small rather than importing
// githost/github's own unexported test fakes across the package boundary.
type fakeGhLocator struct{}

func (fakeGhLocator) Locate(string) (string, []string, bool) {
	return "/usr/local/bin/gh", []string{"/usr/local/bin/gh"}, true
}

// countingGhRunner answers `--version`/`auth status` as always-ok (so Discovery.Status is always
// "ok"), and every `api` call with whatever apiResult is currently set to — swappable mid-test so a
// scenario can flip from a normal response to a rate-limited one. calls counts every invocation
// of ANY kind, exactly what the zero-spawn assertion (gitrpc, next step) needs; this file
// only needs the "was the api call actually skipped" half of that same counter.
type countingGhRunner struct {
	calls     int32
	apiResult github.Result
}

func (r *countingGhRunner) Run(_ context.Context, _ string, spec github.Spec) (github.Result, error) {
	atomic.AddInt32(&r.calls, 1)
	if len(spec.Args) > 0 && spec.Args[0] == "api" {
		return r.apiResult, nil
	}
	return github.Result{ExitCode: 0, Stdout: []byte("gh version 2.42.0 (2024-01-08)\n")}, nil
}

func (r *countingGhRunner) count() int { return int(atomic.LoadInt32(&r.calls)) }

func openPullsJSON() []byte {
	return []byte(`[]`)
}

func onePullJSON(number int, state string, draft bool, headRef string) []byte {
	merged := "null"
	if state == "merged" {
		merged = `"2026-01-01T00:00:00Z"`
		state = "closed"
	}
	// head.repo.owner.login "acme" matches every fixture's own newGhTestFixture repo owner
	// (github.com/acme/widgets) — F11's own same-repo-owner match needs this present and correct,
	// not just headRef, to find these fixtures at all.
	return []byte(`[{"number":` + strconv.Itoa(number) + `,"title":"t","html_url":"u","state":"` + state +
		`","draft":` + strconv.FormatBool(draft) + `,"merged_at":` + merged +
		`,"head":{"ref":"` + headRef + `","sha":"s","repo":{"owner":{"login":"acme"}}},"base":{"ref":"main"},"updated_at":"2026-01-01T00:00:00Z"}]`)
}

// threePullsJSON is a bulk open-PR snapshot (the shape ensureSnapshot's own OpenPulls call
// returns) carrying one open PR each for feature-a/feature-b/feature-c — onePullJSON's own single-
// entry shape has no multi-branch equivalent.
func threePullsJSON() []byte {
	var entries []string
	for i, ref := range []string{"feature-a", "feature-b", "feature-c"} {
		one := onePullJSON(i+1, "open", false, ref)
		entries = append(entries, string(one[1:len(one)-1])) // strip the single entry's own [ ]
	}
	return []byte("[" + strings.Join(entries, ",") + "]")
}

// ghTestFixture wires a Registry with a fake identify+remote runner, a fake watcher, a real
// gitreview.Store under t.TempDir(), and a countingGhRunner-backed github.Client.
type ghTestFixture struct {
	reg      *Registry
	entry    *RepoEntry
	release  func()
	watcher  *fakeWatcher
	ghRunner *countingGhRunner
	review   *gitreview.Store
}

func newGhTestFixture(t *testing.T, remoteURL string) *ghTestFixture {
	t.Helper()
	reg := NewRegistry(githubRemoteRunner{url: remoteURL})
	watcherCh := make(chan *fakeWatcher, 1)
	reg.NewWatcher = func(gitclient.RepoSummary) (Watcher, error) {
		w := newFakeWatcher()
		watcherCh <- w
		return w, nil
	}
	store := gitreview.NewStore(filepath.Join(t.TempDir(), "review.db"))
	reg.Review = store
	t.Cleanup(func() { _ = store.Close() })

	ghRunner := &countingGhRunner{apiResult: github.Result{ExitCode: 0, Stdout: openPullsJSON()}}
	reg.Hosts = githost.Selector{Registry: githost.NewRegistry(github.New(github.Options{Locator: fakeGhLocator{}, Runner: ghRunner, Clock: cliprobe.NewRealClock()}))}

	entry, release, err := reg.Acquire(context.Background(), "git", "/repo")
	if err != nil {
		t.Fatalf("Acquire: %v", err)
	}
	t.Cleanup(release)
	t.Cleanup(reg.Close)

	return &ghTestFixture{
		reg: reg, entry: entry, release: release,
		watcher: <-watcherCh, ghRunner: ghRunner, review: store,
	}
}

// --- cache hit/miss ------------------------------------------------------------------------------

func TestResolveCommitPr_CachesWithinTTL(t *testing.T) {
	t.Parallel()
	f := newGhTestFixture(t, "https://github.com/acme/widgets.git")
	f.ghRunner.apiResult = github.Result{ExitCode: 0, Stdout: onePullJSON(1, "open", false, "feature")}

	r1 := f.entry.ResolveCommitChangeRequests(context.Background(), "sha1")
	if r1.Kind != "ok" || len(r1.ChangeRequests) != 1 {
		t.Fatalf("first resolve = %+v, want ok with one PR", r1)
	}
	before := f.ghRunner.count()

	r2 := f.entry.ResolveCommitChangeRequests(context.Background(), "sha1")
	if r2.Kind != "ok" || len(r2.ChangeRequests) != 1 {
		t.Fatalf("second resolve = %+v, want ok with one PR (cached)", r2)
	}
	if f.ghRunner.count() != before {
		t.Fatalf("gh runner was invoked again (%d -> %d) for a cached sha", before, f.ghRunner.count())
	}
}

func TestResolveCommitPr_DifferentShaMisses(t *testing.T) {
	t.Parallel()
	f := newGhTestFixture(t, "https://github.com/acme/widgets.git")
	f.ghRunner.apiResult = github.Result{ExitCode: 0, Stdout: onePullJSON(1, "open", false, "feature")}

	f.entry.ResolveCommitChangeRequests(context.Background(), "sha1")
	before := f.ghRunner.count()
	f.entry.ResolveCommitChangeRequests(context.Background(), "sha2")
	if f.ghRunner.count() == before {
		t.Fatal("a different sha must not be served from sha1's own cache entry")
	}
}

// --- drop on refsChanged --------------------------------------------------------------------------

func TestRefsChanged_KeepsCommitFactsAndRefreshesInBackground(t *testing.T) {
	t.Parallel()
	f := newGhTestFixture(t, "https://github.com/acme/widgets.git")
	f.ghRunner.apiResult = github.Result{ExitCode: 0, Stdout: onePullJSON(1, "open", false, "feature")}

	first := f.entry.ResolveCommitChangeRequests(context.Background(), "sha1")
	before := f.ghRunner.count()

	f.ghRunner.apiResult = github.Result{ExitCode: 0, Stdout: onePullJSON(2, "open", false, "feature")}
	f.watcher.Fire(gitclient.SignalRefsChanged)
	time.Sleep(20 * time.Millisecond)

	stale := f.entry.ResolveCommitChangeRequests(context.Background(), "sha1")
	if stale.Kind != "ok" || len(stale.ChangeRequests) != 1 || stale.ChangeRequests[0].Number != first.ChangeRequests[0].Number {
		t.Fatalf("a stale entry must be served at once, got %+v", stale)
	}
	deadline := time.Now().Add(2 * time.Second)
	for f.ghRunner.count() == before {
		if time.Now().After(deadline) {
			t.Fatal("a stale entry must trigger a background refresh")
		}
		time.Sleep(10 * time.Millisecond)
	}
	for {
		got := f.entry.ResolveCommitChangeRequests(context.Background(), "sha1")
		if len(got.ChangeRequests) == 1 && got.ChangeRequests[0].Number == 2 {
			break
		}
		if time.Now().After(deadline) {
			t.Fatal("the refreshed answer must replace the stale one")
		}
		time.Sleep(10 * time.Millisecond)
	}
}

func TestRefsChanged_StaleRefreshIsSingleFlight(t *testing.T) {
	t.Parallel()
	f := newGhTestFixture(t, "https://github.com/acme/widgets.git")
	f.ghRunner.apiResult = github.Result{ExitCode: 0, Stdout: onePullJSON(1, "open", false, "feature")}
	f.entry.ResolveCommitChangeRequests(context.Background(), "sha1")
	before := f.ghRunner.count()

	f.watcher.Fire(gitclient.SignalRefsChanged)
	time.Sleep(20 * time.Millisecond)
	var wg sync.WaitGroup
	for i := 0; i < 8; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			f.entry.ResolveCommitChangeRequests(context.Background(), "sha1")
		}()
	}
	wg.Wait()
	time.Sleep(200 * time.Millisecond)
	if got := f.ghRunner.count() - before; got != 1 {
		t.Fatalf("concurrent stale hits must share one refresh, spawned %d", got)
	}
}

// --- the eager purge pass is min-gap throttled -----------------------------------------------------

// TestGhState_EagerPurgeAllowed_ThrottlesRapidCalls: note()'s own refsChanged handler calls drop()
// (dropping the snapshot) immediately before scheduling eagerResolveClosedBranches, on EVERY
// refsChanged — an interactive rebase's dozen-plus signals, or a single `git fetch --prune`, used
// to re-trigger a fresh bulk gh fetch on every one, with nothing anywhere in this path
// throttling it. eagerPurgeAllowed is the gate eagerResolveClosedBranches now checks first, before
// any other work.
func TestGhState_EagerPurgeAllowed_ThrottlesRapidCalls(t *testing.T) {
	t.Parallel()
	s := newHostState()
	if !s.eagerPurgeAllowed() {
		t.Fatal("the first call should always be allowed")
	}
	if s.eagerPurgeAllowed() {
		t.Fatal("a call immediately after the first should be throttled")
	}
	if s.eagerPurgeAllowed() {
		t.Fatal("a third rapid call should also be throttled")
	}

	// Once eagerPurgeMinGap has genuinely elapsed, the gate opens again.
	s.mu.Lock()
	s.lastEagerPurgeAt = time.Now().Add(-eagerPurgeMinGap - time.Millisecond)
	s.mu.Unlock()
	if !s.eagerPurgeAllowed() {
		t.Fatal("a call after the min gap elapsed should be allowed")
	}
}

// --- the breaker suppresses spawns for its whole window -------------------------------------------

func TestBreaker_SuppressesFurtherSpawnsAfterRateLimit(t *testing.T) {
	t.Parallel()
	f := newGhTestFixture(t, "https://github.com/acme/widgets.git")
	f.ghRunner.apiResult = github.Result{ExitCode: 1, Stderr: []byte("gh: API rate limit exceeded for user ID 1. (HTTP 403)")}

	r1 := f.entry.ResolveCommitChangeRequests(context.Background(), "sha1")
	if r1.Kind != "unavailable" || r1.Status == nil || r1.Status.Kind != githost.KindForbidden {
		t.Fatalf("r1 = %+v, want unavailable/forbidden", r1)
	}
	before := f.ghRunner.count()

	// A different, never-before-seen sha would ordinarily spawn again — the breaker must suppress
	// it regardless.
	r2 := f.entry.ResolveCommitChangeRequests(context.Background(), "sha-never-seen")
	if r2.Kind != "unavailable" || r2.Status == nil || !strings.Contains(strings.ToLower(r2.Status.Reason), "rate limit") {
		t.Fatalf("r2 = %+v, want the cached rate-limited forbidden", r2)
	}
	if f.ghRunner.count() != before {
		t.Fatalf("gh runner was invoked again (%d -> %d) while the breaker is armed", before, f.ghRunner.count())
	}
}

func TestBreaker_NotClearedByRefsChanged(t *testing.T) {
	t.Parallel()
	f := newGhTestFixture(t, "https://github.com/acme/widgets.git")
	f.ghRunner.apiResult = github.Result{ExitCode: 1, Stderr: []byte("gh: API rate limit exceeded for user ID 1. (HTTP 403)")}
	f.entry.ResolveCommitChangeRequests(context.Background(), "sha1")
	before := f.ghRunner.count()

	f.watcher.Fire(gitclient.SignalRefsChanged)
	time.Sleep(20 * time.Millisecond)

	r := f.entry.ResolveCommitChangeRequests(context.Background(), "sha-different")
	if r.Kind != "unavailable" {
		t.Fatalf("r = %+v, want the breaker to still be armed after refsChanged (D7)", r)
	}
	if f.ghRunner.count() != before {
		t.Fatalf("gh runner was invoked (%d -> %d) despite the breaker surviving refsChanged", before, f.ghRunner.count())
	}
}

// --- Purge fires exactly once for closed/merged, never for open -----------------------------------

func seedReviewSession(t *testing.T, store *gitreview.Store, repoID, branch string) {
	t.Helper()
	rec := gitreview.FileRecord{
		Path: "a.txt", State: "full", ReviewedAtSHA: "sha1",
		ReviewedAt: time.UnixMilli(1000), BlobOID: "oid1",
		ContentKind: gitreview.ContentBinary,
	}
	if err := store.Put(context.Background(), repoID, branch, rec, nil); err != nil {
		t.Fatalf("seed review session: %v", err)
	}
}

func hasSession(t *testing.T, store *gitreview.Store, repoID, branch string) bool {
	t.Helper()
	recs, err := store.Records(context.Background(), repoID, branch)
	if err != nil {
		t.Fatalf("Records: %v", err)
	}
	return len(recs) > 0
}

func TestResolveBranchPr_PurgesOnClosed(t *testing.T) {
	t.Parallel()
	f := newGhTestFixture(t, "https://github.com/acme/widgets.git")
	repoID := f.entry.Summary.RepoID
	seedReviewSession(t, f.review, repoID, "feature")
	f.ghRunner.apiResult = github.Result{ExitCode: 0, Stdout: onePullJSON(1, "closed", false, "feature")}

	r := f.entry.ResolveBranchChangeRequest(context.Background(), "feature")
	if r.Kind != "ok" || len(r.ChangeRequests) != 1 || r.ChangeRequests[0].State != "closed" {
		t.Fatalf("r = %+v, want ok/closed", r)
	}
	if hasSession(t, f.review, repoID, "feature") {
		t.Fatal("a closed PR must purge the branch's review session")
	}
}

func TestResolveBranchPr_PurgesOnMerged(t *testing.T) {
	t.Parallel()
	f := newGhTestFixture(t, "https://github.com/acme/widgets.git")
	repoID := f.entry.Summary.RepoID
	seedReviewSession(t, f.review, repoID, "feature")
	f.ghRunner.apiResult = github.Result{ExitCode: 0, Stdout: onePullJSON(1, "merged", false, "feature")}

	r := f.entry.ResolveBranchChangeRequest(context.Background(), "feature")
	if r.Kind != "ok" || len(r.ChangeRequests) != 1 || r.ChangeRequests[0].State != "merged" {
		t.Fatalf("r = %+v, want ok/merged", r)
	}
	if hasSession(t, f.review, repoID, "feature") {
		t.Fatal("a merged PR must purge the branch's review session")
	}
}

func TestResolveBranchPr_NeverPurgesOnOpen(t *testing.T) {
	t.Parallel()
	f := newGhTestFixture(t, "https://github.com/acme/widgets.git")
	repoID := f.entry.Summary.RepoID
	seedReviewSession(t, f.review, repoID, "feature")
	f.ghRunner.apiResult = github.Result{ExitCode: 0, Stdout: onePullJSON(1, "open", false, "feature")}

	r := f.entry.ResolveBranchChangeRequest(context.Background(), "feature")
	if r.Kind != "ok" || len(r.ChangeRequests) != 1 || r.ChangeRequests[0].State != "open" {
		t.Fatalf("r = %+v, want ok/open", r)
	}
	if !hasSession(t, f.review, repoID, "feature") {
		t.Fatal("an open PR must never purge the branch's review session")
	}
}

// ResolveBranchChangeRequest used to read the snapshot cache
// (snapshotGet) but never called ensureSnapshot, the one thing that populates it —
// ensureSnapshot had zero callers anywhere in the tree. So on a cold cache, resolving N different
// branches cost N separate `gh api` calls (one full subprocess spawn each) instead of the ONE
// bulk repo-wide fetch. This proves the fix: the first resolve pays the
// one-time Discovery probe plus the one bulk fetch (three gh runner invocations total, matching
// TestOpenPulls_ArgvGoldenAndEarlyStop's own golden argv — page 1 alone, since three entries is
// well under per_page); every OTHER branch resolved after that costs ZERO further gh runner
// invocations, served entirely from the now-warm snapshot.
func TestResolveBranchPr_ColdCacheCostsOneBulkFetchForManyBranches(t *testing.T) {
	t.Parallel()
	f := newGhTestFixture(t, "https://github.com/acme/widgets.git")
	f.ghRunner.apiResult = github.Result{ExitCode: 0, Stdout: threePullsJSON()}

	r1 := f.entry.ResolveBranchChangeRequest(context.Background(), "feature-a")
	if r1.Kind != "ok" || len(r1.ChangeRequests) != 1 || r1.ChangeRequests[0].Number != 1 {
		t.Fatalf("first resolve = %+v, want ok with PR #1", r1)
	}
	before := f.ghRunner.count()

	for i, branch := range []string{"feature-b", "feature-c"} {
		r := f.entry.ResolveBranchChangeRequest(context.Background(), branch)
		if r.Kind != "ok" || len(r.ChangeRequests) != 1 || r.ChangeRequests[0].Number != i+2 {
			t.Fatalf("ResolveBranchChangeRequest(%q) = %+v, want ok with PR #%d", branch, r, i+2)
		}
	}

	if after := f.ghRunner.count(); after != before {
		t.Fatalf("gh runner was invoked %d more times resolving two more branches from an already-warm snapshot, want 0", after-before)
	}
}

// forkSnapshotGhRunner is TestResolveBranchPr_SnapshotForkPrNotBadgedOntoSameNamedLocalBranch's own
// fake: the repo-wide open-PR snapshot (`pulls?state=open`) answers with one PR on branch "main"
// but from a FORK (head.repo.owner.login "forker", not this repo's own "acme") — the per-branch,
// server-side-filtered query (`pulls?head=acme:main`) correctly answers empty, exactly as real
// GitHub would for a query that names a different owner than the fork's.
type forkSnapshotGhRunner struct{ calls int32 }

func (r *forkSnapshotGhRunner) Run(_ context.Context, _ string, spec github.Spec) (github.Result, error) {
	atomic.AddInt32(&r.calls, 1)
	if len(spec.Args) == 0 || spec.Args[0] != "api" {
		return github.Result{ExitCode: 0, Stdout: []byte("gh version 2.42.0 (2024-01-08)\n")}, nil
	}
	last := spec.Args[len(spec.Args)-1]
	switch {
	case strings.Contains(last, "pulls?state=open"):
		return github.Result{ExitCode: 0, Stdout: []byte(
			`[{"number":99,"title":"t","html_url":"u","state":"open","draft":false,"merged_at":null,` +
				`"head":{"ref":"main","sha":"s","repo":{"owner":{"login":"forker"}}},` +
				`"base":{"ref":"main"},"updated_at":"2026-01-01T00:00:00Z"}]`)}, nil
	case strings.Contains(last, "pulls?head="):
		return github.Result{ExitCode: 0, Stdout: []byte(`[]`)}, nil
	default:
		return github.Result{ExitCode: 0, Stdout: []byte(`[]`)}, nil
	}
}

func (r *forkSnapshotGhRunner) count() int { return int(atomic.LoadInt32(&r.calls)) }

// TestResolveBranchPr_SnapshotForkPrNotBadgedOntoSameNamedLocalBranch is the regression proof:
// the repo-wide open-PR snapshot loop used to match a fork's PR onto a
// local branch of the same name by HeadRef alone, with no owner check — a fork's own "main" PR
// would badge onto this repo's local "main" branch even though they are unrelated. It must instead
// fall through to the per-branch query (the one that already filters correctly, server-side) and
// answer "no PR" once that also finds nothing.
func TestResolveBranchPr_SnapshotForkPrNotBadgedOntoSameNamedLocalBranch(t *testing.T) {
	t.Parallel()
	reg := NewRegistry(githubRemoteRunner{url: "https://github.com/acme/widgets.git"})
	watcherCh := make(chan *fakeWatcher, 1)
	reg.NewWatcher = func(gitclient.RepoSummary) (Watcher, error) {
		w := newFakeWatcher()
		watcherCh <- w
		return w, nil
	}
	store := gitreview.NewStore(filepath.Join(t.TempDir(), "review.db"))
	reg.Review = store
	t.Cleanup(func() { _ = store.Close() })

	ghRunner := &forkSnapshotGhRunner{}
	reg.Hosts = githost.Selector{Registry: githost.NewRegistry(github.New(github.Options{Locator: fakeGhLocator{}, Runner: ghRunner, Clock: cliprobe.NewRealClock()}))}

	entry, release, err := reg.Acquire(context.Background(), "git", "/repo")
	if err != nil {
		t.Fatalf("Acquire: %v", err)
	}
	t.Cleanup(release)
	t.Cleanup(reg.Close)
	<-watcherCh

	r := entry.ResolveBranchChangeRequest(context.Background(), "main")
	if r.Kind != "ok" || len(r.ChangeRequests) != 0 {
		t.Fatalf("ResolveBranchChangeRequest(main) = %+v, want ok with NO PRs -- PR #99 belongs to a fork (forker), not this repo (acme)", r)
	}
	// Confirms the snapshot miss genuinely fell through to the per-branch query (its own "no PR
	// here either" answer, not a short-circuit) rather than the empty result coming from anywhere
	// else: one "api" call for the bulk snapshot, one more for the per-branch query.
	if got := ghRunner.count(); got < 2 {
		t.Fatalf("gh runner api calls = %d, want at least 2 (snapshot + per-branch fallthrough)", got)
	}
}

// --- non-GitHub remote costs exactly zero ----------------------------------------------------------

func TestResolveCommitPr_NonGitHubRemoteNeverSpawns(t *testing.T) {
	t.Parallel()
	f := newGhTestFixture(t, "https://gitlab.com/acme/widgets.git")
	r := f.entry.ResolveCommitChangeRequests(context.Background(), "sha1")
	if r.Kind != "disabled" {
		t.Fatalf("r = %+v, want disabled for a non-GitHub remote", r)
	}
	if f.ghRunner.count() != 0 {
		t.Fatalf("gh runner was invoked %d times for a non-GitHub remote, want 0", f.ghRunner.count())
	}
}

// --- single-flight on a cold-cache snapshot fetch ---------------------------------------------------

// singleFlightGhRunner is TestEnsureSnapshot_SingleFlightOnColdCache's own fake Runner. Every "api"
// call whose path is the repo-wide open-PR snapshot's own (`pulls?state=open`) is counted; the
// FIRST one to arrive blocks on release until the test lets it through, so the test can reliably
// get many goroutines racing ensureSnapshot's own cache-miss branch at once before any of them
// finishes — a second (bug-reproducing) call to this same endpoint would return
// immediately rather than blocking, so it shows up as an extra count rather than a deadlock.
// Every other call (the discovery probes) answers immediately, unthrottled.
type singleFlightGhRunner struct {
	mu            sync.Mutex
	snapshotCalls int
	entered       chan struct{}
	release       chan struct{}
	result        github.Result
}

func newSingleFlightGhRunner(result github.Result) *singleFlightGhRunner {
	return &singleFlightGhRunner{entered: make(chan struct{}), release: make(chan struct{}), result: result}
}

func (r *singleFlightGhRunner) Run(_ context.Context, _ string, spec github.Spec) (github.Result, error) {
	if len(spec.Args) == 0 || spec.Args[0] != "api" || !strings.Contains(spec.Args[len(spec.Args)-1], "pulls?state=open") {
		return github.Result{ExitCode: 0, Stdout: []byte("gh version 2.42.0 (2024-01-08)\n")}, nil
	}

	r.mu.Lock()
	r.snapshotCalls++
	first := r.snapshotCalls == 1
	r.mu.Unlock()

	if first {
		close(r.entered)
		<-r.release
	}
	return r.result, nil
}

func (r *singleFlightGhRunner) snapshotCallCount() int {
	r.mu.Lock()
	defer r.mu.Unlock()
	return r.snapshotCalls
}

// TestEnsureSnapshot_SingleFlightOnColdCache is G32 round-3 performance review, finding #6's own
// regression proof: PR_ENSURE_SNAPSHOT_CONCURRENCY (packages/git-ui/src/state/pr.ts) fires up to 6
// concurrent branch.resolveChangeRequest RPCs at once to warm a branch picker on a cold cache. Before
// claimSnapshotFetch/finishSnapshotFetch existed, ensureSnapshot's own cache-miss branch had no
// coordination between concurrent callers at all, so all 6 independently ran their own full
// OpenPulls fetch. This fires 6 concurrent ensureSnapshot calls, holds the first real fetch open
// until every goroutine has had a chance to reach the cache-miss branch, then releases it — and
// asserts the gh runner's own snapshot endpoint was reached exactly once, with every caller still
// getting the SAME correct snapshot back.
func TestEnsureSnapshot_SingleFlightOnColdCache(t *testing.T) {
	t.Parallel()
	reg := NewRegistry(githubRemoteRunner{url: "https://github.com/acme/widgets.git"})
	watcherCh := make(chan *fakeWatcher, 1)
	reg.NewWatcher = func(gitclient.RepoSummary) (Watcher, error) {
		w := newFakeWatcher()
		watcherCh <- w
		return w, nil
	}
	store := gitreview.NewStore(filepath.Join(t.TempDir(), "review.db"))
	reg.Review = store
	t.Cleanup(func() { _ = store.Close() })

	runner := newSingleFlightGhRunner(github.Result{ExitCode: 0, Stdout: threePullsJSON()})
	reg.Hosts = githost.Selector{Registry: githost.NewRegistry(github.New(github.Options{Locator: fakeGhLocator{}, Runner: runner, Clock: cliprobe.NewRealClock()}))}

	entry, release, err := reg.Acquire(context.Background(), "git", "/repo")
	if err != nil {
		t.Fatalf("Acquire: %v", err)
	}
	t.Cleanup(release)
	t.Cleanup(reg.Close)
	<-watcherCh

	ctx := context.Background()
	// Warm hostRepo's own cache first (a single git spawn, via githubRemoteRunner -- never
	// touches the gh runner this test is counting) so every concurrent ensureSnapshot call below
	// exercises only the thing this test is about: the snapshot fetch itself, not a second,
	// unrelated race in hostRepo's own remoteChecked check.
	if _, _, ok := entry.hostRepo(ctx); !ok {
		t.Fatal("hostRepo: want a recognised GitHub remote for a github.com origin")
	}

	const concurrency = 6
	type outcome struct {
		prs    []githost.ChangeRequest
		status githost.Status
	}
	results := make([]outcome, concurrency)
	var wg sync.WaitGroup
	wg.Add(concurrency)
	for i := 0; i < concurrency; i++ {
		go func(i int) {
			defer wg.Done()
			prs, status := entry.ensureSnapshot(ctx)
			results[i] = outcome{prs: prs, status: status}
		}(i)
	}

	select {
	case <-runner.entered:
	case <-time.After(2 * time.Second):
		t.Fatal("no goroutine ever reached the snapshot fetch -- ensureSnapshot never called OpenPulls")
	}
	// Give every other goroutine a chance to reach ensureSnapshot's own cache-miss branch while the
	// leader's fetch is still held open -- this is what actually exercises the race the fix closes,
	// rather than relying on scheduling luck to serialize the calls.
	time.Sleep(20 * time.Millisecond)
	close(runner.release)
	wg.Wait()

	if got := runner.snapshotCallCount(); got != 1 {
		t.Fatalf("gh runner's open-PR snapshot endpoint was called %d times for %d concurrent ensureSnapshot calls on a cold cache, want 1", got, concurrency)
	}
	for i, r := range results {
		if r.status.Kind != githost.KindOK {
			t.Fatalf("results[%d].status = %+v, want KindOK", i, r.status)
		}
		if len(r.prs) != 3 {
			t.Fatalf("results[%d].prs has %d entries, want 3 -- every caller must see the leader's own fetched snapshot", i, len(r.prs))
		}
	}
}

// A cache write that started before a host-setting reset must not land after it.
func TestHostStateDropsPutsFromBeforeAReset(t *testing.T) {
	t.Parallel()
	s := newHostState()
	gen := s.generation()
	s.resetCaches()
	s.snapshotPut(gen, []githost.ChangeRequest{{Number: 1}})
	s.commitCachePut(gen, "sha", []githost.ChangeRequest{{Number: 1}})
	s.branchCachePut(gen, "b", &githost.ChangeRequest{Number: 1})
	if _, st := s.snapshotGet(); st != cacheMiss {
		t.Error("snapshot cached from a previous generation")
	}
	if _, st := s.commitCacheGet("sha"); st != cacheMiss {
		t.Error("commit cached from a previous generation")
	}
	if _, st := s.branchCacheGet("b"); st != cacheMiss {
		t.Error("branch cached from a previous generation")
	}
	s.snapshotPut(s.generation(), nil)
	if _, st := s.snapshotGet(); st != cacheFresh {
		t.Error("a current-generation put was dropped")
	}
}
