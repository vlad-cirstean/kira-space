package dbmcp

import (
	"cmp"
	"context"
	"encoding/json"
	"maps"
	"slices"
	"strings"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/testx"
)

func recvApprovalOrTimeout(t *testing.T, ch chan ApprovalOutcome) ApprovalOutcome {
	t.Helper()
	select {
	case out := <-ch:
		return out
	case <-time.After(2 * time.Second):
		t.Fatal("Request never returned")
		return 0
	}
}

// approvalRecorder stands for the core's queue.
type approvalRecorder struct {
	mu    sync.Mutex
	items map[string]door.Approval
}

func (r *approvalRecorder) Put(a door.Approval) {
	r.mu.Lock()
	defer r.mu.Unlock()
	if r.items == nil {
		r.items = map[string]door.Approval{}
	}
	r.items[a.ID] = a
}

func (r *approvalRecorder) Remove(ref door.ApprovalRef) {
	r.mu.Lock()
	defer r.mu.Unlock()
	delete(r.items, ref.ID)
}

// listed is the broker's pending items, oldest first.
func listed(b *ApprovalBroker) []door.Approval {
	r := b.out.(*approvalRecorder)
	r.mu.Lock()
	defer r.mu.Unlock()
	return slices.SortedFunc(maps.Values(r.items), func(x, y door.Approval) int {
		return cmp.Or(cmp.Compare(x.CreatedAt, y.CreatedAt), cmp.Compare(x.ID, y.ID))
	})
}

// waitItems blocks until the broker lists n items and returns them, oldest first.
func waitItems(t *testing.T, b *ApprovalBroker, n int) []door.Approval {
	t.Helper()
	var items []door.Approval
	testx.WaitUntil(t, 5*time.Second, func() bool {
		items = listed(b)
		return len(items) == n
	})
	return items
}

func requestAsync(b *ApprovalBroker, ctx context.Context, connectionID string) chan ApprovalOutcome {
	done := make(chan ApprovalOutcome, 1)
	go func() { done <- b.Request(ctx, ApprovalRequest{ConnectionID: connectionID}) }()
	return done
}

func requestID(it door.Approval) string { return strings.TrimPrefix(it.ID, it.Kind+":") }

// Every pending request is an item at once, and each answer reaches only its own caller.
func TestApprovalBroker_AnswersEachItemIndependently(t *testing.T) {
	t.Parallel()
	b := NewApprovalBroker(time.Now, &approvalRecorder{})

	doneA := requestAsync(b, context.Background(), "a")
	waitItems(t, b, 1)
	doneB := requestAsync(b, context.Background(), "b")
	waitItems(t, b, 2)
	doneC := requestAsync(b, context.Background(), "c")
	items := waitItems(t, b, 3)

	if err := b.Answer(requestID(items[1]), false, nil); err != nil {
		t.Fatalf("deny b: %v", err)
	}
	if out := recvApprovalOrTimeout(t, doneB); out != ApprovalDenied {
		t.Fatalf("b outcome: got %v, want denied", out)
	}
	for name, ch := range map[string]chan ApprovalOutcome{"a": doneA, "c": doneC} {
		select {
		case out := <-ch:
			t.Fatalf("%s returned %v before its own answer", name, out)
		default:
		}
	}

	_ = b.Answer(requestID(items[0]), true, nil)
	if out := recvApprovalOrTimeout(t, doneA); out != ApprovalApproved {
		t.Fatalf("a outcome: got %v, want approved", out)
	}
	if rest := listed(b); len(rest) != 1 || rest[0].ID != items[2].ID {
		t.Fatalf("queue = %+v, want only c", rest)
	}
	_ = b.Answer(requestID(items[2]), true, nil)
	if out := recvApprovalOrTimeout(t, doneC); out != ApprovalApproved {
		t.Fatalf("c outcome: got %v", out)
	}
}

func TestApprovalBroker_DoubleApprove_ReportsAlreadyResolved(t *testing.T) {
	t.Parallel()
	b := NewApprovalBroker(time.Now, &approvalRecorder{})

	done := requestAsync(b, context.Background(), "a")
	id := requestID(waitItems(t, b, 1)[0])

	if got := b.Approve(id); got != ApprovalActionResolved {
		t.Fatalf("first approve: got %v", got)
	}
	if out := <-done; out != ApprovalApproved {
		t.Fatalf("outcome: got %v", out)
	}
	if got := b.Approve(id); got != ApprovalActionAlreadyResolved {
		t.Fatalf("second approve: got %v, want AlreadyResolved", got)
	}
	if got := b.Deny(id); got != ApprovalActionAlreadyResolved {
		t.Fatalf("deny after approve: got %v, want AlreadyResolved", got)
	}
	if left := listed(b); len(left) != 0 {
		t.Fatalf("queue must stay empty, got %+v", left)
	}
}

// Request selects on the caller's ctx, so a disconnected client's request resolves as abandoned.
func TestApprovalBroker_CtxCancelLeavesOtherItems(t *testing.T) {
	t.Parallel()
	b := NewApprovalBroker(time.Now, &approvalRecorder{})

	doneA := requestAsync(b, context.Background(), "a")
	first := waitItems(t, b, 1)[0]

	ctxB, cancelB := context.WithCancel(context.Background())
	doneB := requestAsync(b, ctxB, "b")
	waitItems(t, b, 2)

	cancelB()
	if out := recvApprovalOrTimeout(t, doneB); out != ApprovalAbandoned {
		t.Fatalf("b outcome: got %v, want ApprovalAbandoned", out)
	}
	if left := listed(b); len(left) != 1 || left[0].ID != first.ID {
		t.Fatalf("after cancelling b: %+v, want only a", left)
	}

	b.Approve(requestID(first))
	if out := recvApprovalOrTimeout(t, doneA); out != ApprovalApproved {
		t.Fatalf("a outcome: got %v", out)
	}
}

// A far-past "now" makes ExpiresAt already elapsed, so the timer fires with no real sleep.
func TestApprovalBroker_DeadlineExpiresWithInjectedClock(t *testing.T) {
	t.Parallel()
	longAgo := time.Unix(0, 0)
	b := NewApprovalBroker(func() time.Time { return longAgo }, &approvalRecorder{})

	done := requestAsync(b, context.Background(), "a")
	if out := recvApprovalOrTimeout(t, done); out != ApprovalTimedOut {
		t.Fatalf("got %v, want ApprovalTimedOut", out)
	}
	if left := listed(b); len(left) != 0 {
		t.Fatalf("after timeout: %+v, want empty", left)
	}
}

// An MCP client can loop run_query, so the broker denies immediately past its cap.
func TestApprovalBroker_QueueBoundedAgainstUnlimitedEnqueue(t *testing.T) {
	t.Parallel()
	b := NewApprovalBroker(time.Now, &approvalRecorder{})

	results := make([]chan ApprovalOutcome, 0, maxPendingApprovals)
	for i := 0; i < maxPendingApprovals; i++ {
		results = append(results, requestAsync(b, context.Background(), "c"))
		waitItems(t, b, i+1)
	}

	if out := b.Request(context.Background(), ApprovalRequest{ConnectionID: "over-cap"}); out != ApprovalQueueFull {
		t.Fatalf("over-cap outcome: got %v, want ApprovalQueueFull", out)
	}
	if n := len(listed(b)); n != maxPendingApprovals {
		t.Fatalf("queue = %d, want unchanged %d", n, maxPendingApprovals)
	}
	for _, done := range results {
		select {
		case <-done:
			t.Fatal("an already-queued request resolved on its own")
		default:
		}
	}
}

// App quit or server toggle-off must not leave run_query blocked; the broker works after toggling
// back on.
func TestApprovalBroker_AbandonAll_ReleasesAndStaysUsable(t *testing.T) {
	t.Parallel()
	b := NewApprovalBroker(time.Now, &approvalRecorder{})

	doneA := requestAsync(b, context.Background(), "a")
	waitItems(t, b, 1)
	doneB := requestAsync(b, context.Background(), "b")
	waitItems(t, b, 2)

	b.AbandonAll()
	for name, ch := range map[string]chan ApprovalOutcome{"a": doneA, "b": doneB} {
		if out := recvApprovalOrTimeout(t, ch); out != ApprovalAbandoned {
			t.Fatalf("%s outcome: got %v, want ApprovalAbandoned", name, out)
		}
	}
	if left := listed(b); len(left) != 0 {
		t.Fatalf("after AbandonAll: %+v, want empty", left)
	}

	doneC := requestAsync(b, context.Background(), "c")
	c := waitItems(t, b, 1)[0]
	b.Approve(requestID(c))
	if out := recvApprovalOrTimeout(t, doneC); out != ApprovalApproved {
		t.Fatalf("c outcome: got %v", out)
	}
}

func requestHeldAsync(b *ApprovalBroker, ctx context.Context, size int) chan ApprovalOutcome {
	done := make(chan ApprovalOutcome, 1)
	go func() {
		done <- b.Request(ctx, ApprovalRequest{Stage: ApprovalStageResponse, Response: &ApprovalResponse{Bytes: size}})
	}()
	return done
}

func heldBytesOf(b *ApprovalBroker) int {
	b.mu.Lock()
	defer b.mu.Unlock()
	return b.heldBytes
}

// Held results are capped per result and in total; every way an entry ends returns its bytes.
func TestApprovalBroker_HeldCaps(t *testing.T) {
	t.Parallel()
	const per, total = 10, 20
	overPer := ApprovalRequest{Response: &ApprovalResponse{Bytes: per + 1}}
	overTotal := ApprovalRequest{Response: &ApprovalResponse{Bytes: 1}}

	releases := map[string]func(b *ApprovalBroker, first string, cancel context.CancelFunc){
		"approve": func(b *ApprovalBroker, first string, _ context.CancelFunc) { b.Approve(first) },
		"deny":    func(b *ApprovalBroker, first string, _ context.CancelFunc) { b.Deny(first) },
		"cancel":  func(_ *ApprovalBroker, _ string, cancel context.CancelFunc) { cancel() },
		"abandon": func(b *ApprovalBroker, _ string, _ context.CancelFunc) { b.AbandonAll() },
	}
	for name, release := range releases {
		t.Run(name, func(t *testing.T) {
			t.Parallel()
			b := newApprovalBrokerCaps(time.Now, &approvalRecorder{}, per, total)
			if out := b.Request(context.Background(), overPer); out != ApprovalTooLarge {
				t.Fatalf("over the per-result cap: got %v, want ApprovalTooLarge", out)
			}
			ctx, cancel := context.WithCancel(context.Background())
			defer cancel()
			first := requestHeldAsync(b, ctx, per)
			waitItems(t, b, 1)
			second := requestHeldAsync(b, context.Background(), per)
			items := waitItems(t, b, 2)
			if out := b.Request(context.Background(), overTotal); out != ApprovalHeldFull {
				t.Fatalf("over the total: got %v, want ApprovalHeldFull", out)
			}
			if n := len(items); n != 2 || heldBytesOf(b) != total {
				t.Fatalf("refused results must raise no item: %d items, %d bytes", n, heldBytesOf(b))
			}
			release(b, requestID(items[0]), cancel)
			recvApprovalOrTimeout(t, first)
			b.Deny(requestID(items[1]))
			recvApprovalOrTimeout(t, second)
			if got := heldBytesOf(b); got != 0 {
				t.Fatalf("held bytes after %s = %d, want 0", name, got)
			}
		})
	}

	t.Run("timeout", func(t *testing.T) {
		t.Parallel()
		soon := func() time.Time { return time.Now().Add(-ApprovalTimeout + 50*time.Millisecond) }
		b := newApprovalBrokerCaps(soon, &approvalRecorder{}, per, total)
		if out := recvApprovalOrTimeout(t, requestHeldAsync(b, context.Background(), per)); out != ApprovalTimedOut {
			t.Fatalf("got %v, want ApprovalTimedOut", out)
		}
		if got := heldBytesOf(b); got != 0 {
			t.Fatalf("held bytes after timeout = %d, want 0", got)
		}
	})
}

// A choice rides only an approval whose item offers it; else a contract error and the item stays
// pending.
func TestApprovalBroker_ChoiceOnlyWhereOffered(t *testing.T) {
	t.Parallel()
	b := NewApprovalBroker(time.Now, &approvalRecorder{})
	offered := make(chan ApprovalChoice, 1)
	go func() {
		_, c := b.RequestChoice(context.Background(), ApprovalRequest{ConnectionID: "a", OfferReview: true})
		offered <- c
	}()
	waitItems(t, b, 1)
	plain := requestAsync(b, context.Background(), "b")
	items := waitItems(t, b, 2)
	answer := func(it door.Approval, options string) error {
		return b.Answer(requestID(it), true, json.RawMessage(options))
	}

	for name, tc := range map[string]struct {
		item    door.Approval
		options string
	}{
		"not offered":   {items[1], `{"reviewResult":true}`},
		"unknown field": {items[0], `{"reviewResult":true,"extra":1}`},
	} {
		if err := answer(tc.item, tc.options); err == nil {
			t.Fatalf("%s: got no error, want a contract error", name)
		}
	}
	if n := len(listed(b)); n != 2 {
		t.Fatalf("a refused answer left %d items, want 2", n)
	}
	if err := answer(items[0], `{"reviewResult":true}`); err != nil {
		t.Fatalf("offered: %v", err)
	}
	if c := <-offered; !c.ReviewResult {
		t.Fatal("choice lost")
	}
	b.Approve(requestID(items[1]))
	recvApprovalOrTimeout(t, plain)
}
