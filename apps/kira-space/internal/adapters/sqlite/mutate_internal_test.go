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

// flippingCtx cancels after exactly `after` Err() checks (adapters.CheckNotStarted calls). Only Err()
// counts: modernc calls Done() on every statement (interruptOnDone). After the threshold the channel closes
// and the driver interrupts like a real cancel, including BEGIN IMMEDIATE/COMMIT; cleanup ROLLBACK uses a
// detached cleanupCtx. Deterministic, no sleeps; tests sweep every plausible index.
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

// Calls mutate() directly, not a.Mutate: runOnConn runs work on an adapter-owned driverCtx (abort.go's
// "opposite polarity"), so caller cancellation never reaches BEGIN IMMEDIATE/COMMIT. Postgres and
// mysqlfamily tests do the same.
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

		// A cancellation at or before COMMIT leaves row 1 undetermined: modernc fires sqlite3_interrupt
		// from a goroutine racing completion (database/sql documents the Tx.Commit ambiguity). The
		// guarantee is that the transaction always ends, so a follow-up mutate on the single pooled
		// connection must finish quickly.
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
