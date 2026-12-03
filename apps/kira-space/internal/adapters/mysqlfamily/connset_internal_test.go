package mysqlfamily

import (
	"context"
	"database/sql"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// White-box coverage of Acquire's per-connection lock with a fake Dial returning a prebuilt connEntry (nil
// *sql.Conn, never dereferenced); no network.

func connSetWithFakeEntries(entries map[string]*connEntry) *ConnSet {
	return &ConnSet{inner: adapters.NewConnSet(adapters.ConnSetOptions[string, *connEntry]{
		Dial:    func(_ context.Context, key string) (*connEntry, error) { return entries[key], nil },
		Close:   func(context.Context, *connEntry) {},
		Max:     maxConns,
		Primary: primaryKey,
	})}
}

// Regression: Get returned a bare *sql.Conn with no lock, so concurrent callers shared the pinned
// connection. The second Acquire must wait for the first release().
func TestAcquireSerializesTwoCallersOnTheSameConnection(t *testing.T) {
	s := connSetWithFakeEntries(map[string]*connEntry{
		primaryKey: {conn: (*sql.Conn)(nil), threadID: 42},
	})
	ctx := context.Background()

	_, release1, err := s.Acquire(ctx, "")
	if err != nil {
		t.Fatalf("first Acquire: %v", err)
	}

	secondAcquired := make(chan struct{})
	go func() {
		_, release2, err := s.Acquire(ctx, "")
		if err != nil {
			t.Errorf("second Acquire: %v", err)
			close(secondAcquired)
			return
		}
		close(secondAcquired)
		release2()
	}()

	select {
	case <-secondAcquired:
		t.Fatal("second Acquire returned before the first caller's release() ran — the two callers were not serialized")
	case <-time.After(50 * time.Millisecond):
		// Expected: the second Acquire is still blocked on the entry's own lock.
	}

	release1()

	select {
	case <-secondAcquired:
		// The second Acquire unblocked once the first released, as it must.
	case <-time.After(1 * time.Second):
		t.Fatal("second Acquire never unblocked after the first caller's release()")
	}
}

// The lock is per connection: different databases must not block each other.
func TestAcquireOnDifferentDatabasesDoesNotSerialize(t *testing.T) {
	s := connSetWithFakeEntries(map[string]*connEntry{
		primaryKey: {conn: (*sql.Conn)(nil), threadID: 42},
		"dbtwo":    {conn: (*sql.Conn)(nil), threadID: 43},
	})
	ctx := context.Background()

	_, release1, err := s.Acquire(ctx, "")
	if err != nil {
		t.Fatalf("Acquire(primary): %v", err)
	}
	defer release1()

	done := make(chan struct{})
	go func() {
		_, release2, err := s.Acquire(ctx, "dbtwo")
		if err != nil {
			t.Errorf("Acquire(dbtwo): %v", err)
		} else {
			release2()
		}
		close(done)
	}()

	select {
	case <-done:
		// Expected: a different database's entry acquires immediately.
	case <-time.After(1 * time.Second):
		t.Fatal("Acquire on a different database blocked behind an unrelated connection's lock")
	}
}
