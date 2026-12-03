package postgres

import (
	"context"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/jackc/pgx/v5"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Postgres-specific wiring onto adapters.ConnSet: primaryKey normalization lines up with dial's database
// argument, and concurrent dials for one database serialize.
func TestAcquire_SingleFlightPerDatabase(t *testing.T) {
	old := pgxConnect
	t.Cleanup(func() { pgxConnect = old })

	var inFlight, maxInFlight, totalDials int32
	var gotDatabase atomic.Value
	pgxConnect = func(ctx context.Context, cfg *pgx.ConnConfig) (*pgx.Conn, error) {
		gotDatabase.Store(cfg.Database)
		n := atomic.AddInt32(&inFlight, 1)
		atomic.AddInt32(&totalDials, 1)
		for {
			m := atomic.LoadInt32(&maxInFlight)
			if n <= m || atomic.CompareAndSwapInt32(&maxInFlight, m, n) {
				break
			}
		}
		time.Sleep(20 * time.Millisecond)
		atomic.AddInt32(&inFlight, -1)
		return nil, context.DeadlineExceeded
	}

	s := NewConnSet(model.ResolvedConnectionConfig{}, func(string, string) {})
	const callers = 12
	var wg sync.WaitGroup
	wg.Add(callers)
	for i := 0; i < callers; i++ {
		go func() {
			defer wg.Done()
			_, _, _ = s.Acquire(context.Background(), "")
		}()
	}
	wg.Wait()

	if got := atomic.LoadInt32(&maxInFlight); got > 1 {
		t.Errorf("max concurrent dials for the primary database = %d, want at most 1", got)
	}
	if atomic.LoadInt32(&totalDials) == 0 {
		t.Fatal("pgxConnect was never called at all")
	}
	// dial must see the real database argument ("" falls back to "postgres"), never the primaryKey sentinel.
	if got := gotDatabase.Load(); got != "postgres" {
		t.Errorf("dial's own database argument = %q, want the unmapped default (\"postgres\"), not the primaryKey sentinel", got)
	}
}
