package adapters_test

import (
	"context"
	"errors"
	"sync/atomic"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

func TestRunWithAbortRace_CallerCtxCancelledDoesNotReachIssue(t *testing.T) {
	ctx, cancel := context.WithCancel(context.Background())
	issueSawDone := make(chan bool, 1)
	releaseCh := make(chan struct{})

	go func() {
		time.Sleep(20 * time.Millisecond)
		cancel()
	}()

	// issue stays parked until the test lets it go, so a return before then proves RunWithAbortRace
	// did not wait for issue.
	issueGo := make(chan struct{})
	var forced atomic.Bool
	guard := time.AfterFunc(5*time.Second, func() { forced.Store(true); close(issueGo) })
	_, err := adapters.RunWithAbortRace(ctx, func() { close(releaseCh) }, func(issueCtx context.Context) (int, error) {
		// issueCtx must not observe the caller's cancel (context.WithoutCancel).
		select {
		case <-issueCtx.Done():
			issueSawDone <- true
		case <-issueGo:
			issueSawDone <- false
		}
		return 0, nil
	})
	if guard.Stop() {
		close(issueGo)
	}
	if forced.Load() {
		t.Error("RunWithAbortRace waited for issue instead of returning on ctx.Done()")
	}

	var ae *adapters.Error
	if !errors.As(err, &ae) || ae.Code != adapters.CodeCancelled {
		t.Fatalf("got %v, want an E_CANCELLED *adapters.Error", err)
	}
	if <-issueSawDone {
		t.Error("issue's own context observed Done() — it must be detached from the caller's ctx")
	}

	select {
	case <-releaseCh:
	case <-time.After(1 * time.Second):
		t.Error("release was never called once issue actually settled")
	}
}
