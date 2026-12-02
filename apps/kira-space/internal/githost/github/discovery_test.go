package github

import (
	"context"
	"testing"
	"time"
)

type fakeLocator struct {
	path   string
	probed []string
	found  bool
}

func (f fakeLocator) Locate(string) (string, []string, bool) { return f.path, f.probed, f.found }

// fakeRunner is keyed by the first arg (--version / auth) so a test can script each step's output
// independently — never a real `gh` (F13).
type fakeRunner struct {
	byFirstArg map[string]Result
	errByArg   map[string]error
	calls      int
	// blockOnCtx, when set, blocks Run until it observes ctx.Done() and returns ctx.Err() — the
	// seam TestDiscovery_CancelledCallerContextIsNotCachedAsUnusable needs to prove a
	// caller-cancelled ctx (not a versionProbeTimeout/authProbeTimeout sub-timeout) is never
	// cached as though gh itself failed.
	blockOnCtx bool
}

func (f *fakeRunner) Run(ctx context.Context, _ string, spec Spec) (Result, error) {
	f.calls++
	if f.blockOnCtx {
		<-ctx.Done()
		return Result{}, ctx.Err()
	}
	key := ""
	if len(spec.Args) > 0 {
		key = spec.Args[0]
	}
	if err, ok := f.errByArg[key]; ok {
		return Result{}, err
	}
	return f.byFirstArg[key], nil
}

type fakeClock struct{ now time.Time }

func (f *fakeClock) Now() time.Time          { return f.now }
func (f *fakeClock) advance(d time.Duration) { f.now = f.now.Add(d) }

func okRunner() *fakeRunner {
	return &fakeRunner{byFirstArg: map[string]Result{
		"--version": {ExitCode: 0, Stdout: []byte("gh version 2.42.0 (2024-01-08)\n")},
		"auth":      {ExitCode: 0, Stdout: []byte("Logged in to github.com account octocat (keyring)\n")},
	}}
}

func TestDiscovery_NotFound(t *testing.T) {
	d := NewDiscovery(fakeLocator{found: false, probed: []string{"a", "b"}}, &fakeRunner{}, &fakeClock{})
	status := d.Status(context.Background(), "github.com")
	if status.Kind != KindNotFound {
		t.Fatalf("Kind = %q, want notFound", status.Kind)
	}
	if len(status.Probed) != 2 {
		t.Fatalf("Probed = %v, want the locator's own list", status.Probed)
	}
}

func TestDiscovery_OK(t *testing.T) {
	d := NewDiscovery(fakeLocator{found: true, path: "/usr/local/bin/gh"}, okRunner(), &fakeClock{})
	status := d.Status(context.Background(), "github.com")
	if status.Kind != KindOK || status.Version != "2.42.0" || status.Account != "octocat" {
		t.Fatalf("status = %+v, want ok/2.42.0/octocat", status)
	}
}

func TestDiscovery_Unauthenticated(t *testing.T) {
	runner := &fakeRunner{byFirstArg: map[string]Result{
		"--version": {ExitCode: 0, Stdout: []byte("gh version 2.42.0 (2024-01-08)\n")},
		"auth":      {ExitCode: 1, Stderr: []byte("You are not logged into any GitHub hosts.\n")},
	}}
	d := NewDiscovery(fakeLocator{found: true, path: "/usr/local/bin/gh"}, runner, &fakeClock{})
	status := d.Status(context.Background(), "github.com")
	if status.Kind != KindUnauthenticated || status.Reason == "" {
		t.Fatalf("status = %+v, want unauthenticated with a reason", status)
	}
}

func TestDiscovery_UnparseableVersionIsNotFound(t *testing.T) {
	runner := &fakeRunner{byFirstArg: map[string]Result{
		"--version": {ExitCode: 0, Stdout: []byte("garbage\n")},
	}}
	d := NewDiscovery(fakeLocator{found: true, path: "/usr/local/bin/gh"}, runner, &fakeClock{})
	status := d.Status(context.Background(), "github.com")
	if status.Kind != KindNotFound {
		t.Fatalf("Kind = %q, want notFound", status.Kind)
	}
}

// TestDiscovery_ProbeOrder_VersionBeforeAuth proves D3's own three-step order: auth status is
// never even attempted when --version itself fails.
func TestDiscovery_ProbeOrder_VersionBeforeAuth(t *testing.T) {
	runner := &fakeRunner{byFirstArg: map[string]Result{
		"--version": {ExitCode: 1},
	}}
	d := NewDiscovery(fakeLocator{found: true, path: "/usr/local/bin/gh"}, runner, &fakeClock{})
	status := d.Status(context.Background(), "github.com")
	if status.Kind != KindNotFound {
		t.Fatalf("Kind = %q, want notFound", status.Kind)
	}
	if runner.calls != 1 {
		t.Fatalf("runner.calls = %d, want 1 (auth status must not run when --version fails)", runner.calls)
	}
}

// TestDiscovery_CancelledCallerContextIsNotCachedAsUnusable proves the github-package mirror of
// gitclient's own discovery.go (apps/kira-space/internal/gitclient/discovery_test.go's own test
// of the same name): a caller cancelling its own ctx (not probe's internal
// versionProbeTimeout/authProbeTimeout) while the --version probe is in flight must not poison the
// 30s cache with a "not found" verdict for every OTHER caller's Status(host). Without the fix,
// fakeRunner's blockOnCtx path returning ctx.Err()
// (context.Canceled) landed in the generic `err != nil` branch, got cached under the not-ok TTL, and the
// fresh, uncancelled caller below would be served that poisoned entry instead of triggering its
// own probe.
func TestDiscovery_CancelledCallerContextIsNotCachedAsUnusable(t *testing.T) {
	runner := &fakeRunner{blockOnCtx: true}
	d := NewDiscovery(fakeLocator{found: true, path: "/usr/local/bin/gh"}, runner, &fakeClock{})

	ctx, cancel := context.WithCancel(context.Background())
	done := make(chan Status, 1)
	go func() { done <- d.Status(ctx, "github.com") }()
	cancel() // caller cancellation, not a timeout — versionProbeTimeout (5s) never elapses.

	var status Status
	select {
	case status = <-done:
	case <-time.After(2 * time.Second):
		t.Fatal("Status did not return promptly after its ctx was cancelled")
	}
	if status.Kind != KindNotFound {
		t.Fatalf("Kind = %q, want notFound (for THIS caller's own aborted request)", status.Kind)
	}

	// A fresh, healthy caller with its own uncancelled ctx must get a real probe, not the
	// cancelled caller's cached leftovers.
	runner.blockOnCtx = false
	runner.byFirstArg = okRunner().byFirstArg
	fresh := d.Status(context.Background(), "github.com")
	if fresh.Kind != KindOK {
		t.Fatalf("second Status (fresh ctx) = %+v, want kind=ok -- the cancelled caller's "+
			"result must not have been cached", fresh)
	}
	if runner.calls != 3 {
		t.Fatalf("runner.calls = %d, want 3 (1 for the cancelled probe's blocked --version call, "+
			"2 for the fresh caller's own full --version+auth probe — it must not reuse a cached "+
			"result)", runner.calls)
	}
}
