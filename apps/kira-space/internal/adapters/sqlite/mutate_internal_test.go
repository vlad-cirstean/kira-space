package sqlite

import (
	"context"
	"database/sql"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	_ "modernc.org/sqlite"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/testsupport"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// flippingCtx simulates a cancellation landing after exactly `after` ctx.Err() checks:
// adapters.CheckNotStarted's calls (query.go runRows/runCommand), the only explicit "was this op
// cancelled" asks in this package. Done() never advances the counter, only Err() does:
// modernc.org/sqlite calls ctx.Done() on every statement (interruptOnDone), so counting there would
// advance the count regardless of real cancellation. Once Err() checks cross `after`, the channel
// closes and the driver interrupts as a real cancel() would, including BEGIN IMMEDIATE/COMMIT; only
// the cleanup ROLLBACK runs on a detached cleanupCtx and never trips the counter. This forces a
// cancellation at a deterministic point in mutate()'s ctx-checked calls without sleeps or races;
// which call lands where is not exported surface, so tests sweep every plausible index.
type flippingCtx struct {
	context.Context
	calls *int32
	after int32
	done  chan struct{}
	once  *sync.Once
}

func newFlippingCtx(after int32) flippingCtx {
	var calls int32
	return flippingCtx{
		Context: context.Background(), calls: &calls, after: after,
		done: make(chan struct{}), once: &sync.Once{},
	}
}

func (c flippingCtx) Err() error {
	if atomic.AddInt32(c.calls, 1) > c.after {
		c.once.Do(func() { close(c.done) })
		return context.Canceled
	}
	return nil
}
func (c flippingCtx) Done() <-chan struct{} {
	return c.done
}

func orderItemsQuantityPlan(id, quantity string) model.MutationPlan {
	return model.MutationPlan{
		Path: model.NodePath{ConnectionID: "test", Segments: []model.PathSegment{
			{Kind: "database", Name: "main"}, {Kind: "table", Name: "order_items"},
		}},
		Ops: []model.MutationRowOp{{
			Kind:    "update",
			Key:     model.RowValues{{Name: "id", Value: &id}},
			Changes: model.RowValues{{Name: "quantity", Value: &quantity}},
		}},
	}
}

// TestMutateCancelledMidTransactionDoesNotLeakOpenTransaction calls mutate() directly (same
// package), not a.Mutate through the exported Adapter: runOnConn wraps every op in
// adapters.RunWithAbortRace (sqlite's "opposite polarity", see abort.go), running the work on an
// adapter-owned driverCtx derived from context.Background(), so a caller-side cancellation only
// races "give up waiting" and never reaches mutate()'s BEGIN IMMEDIATE/COMMIT sequence. A direct
// call, as the postgres and mysqlfamily equivalents make, is the only way to land a cancellation
// inside the code under test.
func TestMutateCancelledMidTransactionDoesNotLeakOpenTransaction(t *testing.T) {
	fixture := testsupport.StartSqlite(t)
	db, err := sql.Open("sqlite", "file:"+fixture.Path)
	if err != nil {
		t.Fatalf("sql.Open: %v", err)
	}
	defer db.Close()
	// Mirrors the adapter's own Connect (adapter.go): a single physical connection, so a *sql.Conn
	// returned to the pool mid-transaction (this bug) is the very next *sql.Conn any later op gets.
	db.SetMaxOpenConns(1)

	readQuantity := func(id string) string {
		t.Helper()
		var quantity string
		if err := db.QueryRow("SELECT quantity FROM order_items WHERE id = ?", id).Scan(&quantity); err != nil {
			t.Fatalf("readQuantity(%s): %v", id, err)
		}
		return quantity
	}
	baseline := readQuantity("1")

	runMutate := func(ctx context.Context, opID string, plan model.MutationPlan) error {
		t.Helper()
		conn, err := db.Conn(context.Background())
		if err != nil {
			t.Fatalf("Conn: %v", err)
		}
		defer conn.Close()
		_, err = mutate(ctx, conn, adapters.NewOpCtx(opID), false, plan)
		return err
	}

	for after := int32(1); after <= 20; after++ {
		ctx := newFlippingCtx(after)
		err := runMutate(ctx, "op-cancel", orderItemsQuantityPlan("1", "77"))
		if err == nil {
			// This `after` fell past every ctx check mutate() makes (COMMIT included) — the mutate
			// ran to completion normally. Reset row 1 and move on.
			if got := readQuantity("1"); got != "77" {
				t.Fatalf("after=%d: mutate reported success but quantity = %s, want 77", after, got)
			}
			if err := runMutate(context.Background(), "op-reset", orderItemsQuantityPlan("1", baseline)); err != nil {
				t.Fatalf("after=%d: reset mutate: %v", after, err)
			}
			continue
		}

		// A cancellation landed at or before COMMIT. What row 1 holds is not determined for sqlite:
		// modernc.org/sqlite fires sqlite3_interrupt() from a background goroutine racing the statement's
		// completion (interruptOnDone), the ambiguity database/sql documents for a cancelled Tx.Commit
		// ("the operation may have succeeded"); reproducible under heavy CPU contention. The deterministic
		// guarantee is narrower: the transaction is always ended (rolled back or committed), never left
		// open. An unrelated follow-up mutate on the same pooled connection (SetMaxOpenConns(1)) with a
		// bounded ctx must complete quickly instead of hanging behind a stale open transaction.
		followUpCtx, cancel := context.WithTimeout(context.Background(), 5*time.Second)
		err = runMutate(followUpCtx, "op-followup", orderItemsQuantityPlan("2", "55"))
		cancel()
		if err != nil {
			t.Fatalf("after=%d: follow-up mutate on a different row: %v (the earlier cancellation left a stale open transaction)", after, err)
		}
		// Reset both rows for the next sweep value, regardless of whether row 1's cancelled write
		// happened to land (see comment above).
		if err := runMutate(context.Background(), "op-reset", orderItemsQuantityPlan("1", baseline)); err != nil {
			t.Fatalf("after=%d: reset row 1: %v", after, err)
		}
		if err := runMutate(context.Background(), "op-reset-2", orderItemsQuantityPlan("2", "1")); err != nil {
			t.Fatalf("after=%d: reset row 2: %v", after, err)
		}
	}
}
