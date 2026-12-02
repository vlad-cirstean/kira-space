package cliprobe

import (
	"context"
	"reflect"
	"sort"
	"testing"
	"time"
)

type fakeClock struct{ now time.Time }

func (f *fakeClock) Now() time.Time          { return f.now }
func (f *fakeClock) advance(d time.Duration) { f.now = f.now.Add(d) }

func boolCache(clock Clock) *Cache[bool] {
	return NewCache(clock, Asymmetric(func(ok bool) bool { return ok }))
}

func counting(v bool, calls *int) func(context.Context) bool {
	return func(context.Context) bool { *calls++; return v }
}

func TestCache_AsymmetricTTL(t *testing.T) {
	cases := []struct {
		name    string
		ok      bool
		advance time.Duration
		calls   int
	}{
		{"ok cached within 5m", true, OKTTL - time.Second, 1},
		{"ok reprobes after 5m", true, OKTTL + time.Second, 2},
		{"not ok cached within 30s", false, NotOKTTL - time.Second, 1},
		{"not ok reprobes after 30s", false, NotOKTTL + time.Second, 2},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			clock := &fakeClock{}
			cache, calls := boolCache(clock), 0
			cache.Get(context.Background(), "k", counting(c.ok, &calls))
			clock.advance(c.advance)
			cache.Get(context.Background(), "k", counting(c.ok, &calls))
			if calls != c.calls {
				t.Fatalf("probes = %d, want %d", calls, c.calls)
			}
		})
	}
}

func TestCache_ZeroTTLNeverFresh(t *testing.T) {
	cache := NewCache(&fakeClock{}, func(bool) time.Duration { return 0 })
	calls := 0
	cache.Get(context.Background(), "k", counting(true, &calls))
	cache.Get(context.Background(), "k", counting(true, &calls))
	if calls != 2 {
		t.Fatalf("probes = %d, want 2", calls)
	}
}

func TestCache_KeysCacheSeparately(t *testing.T) {
	cache, calls := boolCache(&fakeClock{}), 0
	cache.Get(context.Background(), "a", counting(true, &calls))
	cache.Get(context.Background(), "b", counting(true, &calls))
	if calls != 2 {
		t.Fatalf("probes = %d, want 2", calls)
	}
}

func TestCache_CancelledCallerNotCached(t *testing.T) {
	cache, calls := boolCache(&fakeClock{}), 0
	ctx, cancel := context.WithCancel(context.Background())
	cancel()
	cache.Get(ctx, "k", counting(false, &calls))
	if _, ok := cache.Peek("k"); ok {
		t.Fatal("cancelled caller's result was cached")
	}
	cache.Get(context.Background(), "k", counting(true, &calls))
	if calls != 2 {
		t.Fatalf("probes = %d, want 2", calls)
	}
}

func TestCache_ProbeMayReenter(t *testing.T) {
	cache := boolCache(&fakeClock{})
	got := cache.Get(context.Background(), "outer", func(ctx context.Context) bool {
		return cache.Get(ctx, "inner", func(context.Context) bool { return true })
	})
	if !got {
		t.Fatal("re-entrant Get deadlocked or lost the value")
	}
}

func TestCache_KeysPeekForgetClear(t *testing.T) {
	cache, calls := boolCache(&fakeClock{}), 0
	cache.Get(context.Background(), "ok", counting(true, &calls))
	cache.Get(context.Background(), "bad", counting(false, &calls))
	keys := cache.Keys(func(ok bool) bool { return ok })
	sort.Strings(keys)
	if !reflect.DeepEqual(keys, []string{"ok"}) {
		t.Fatalf("Keys = %v, want [ok]", keys)
	}
	cache.Forget("ok", "missing")
	if _, ok := cache.Peek("ok"); ok {
		t.Fatal("Forget kept the key")
	}
	cache.Clear()
	if _, ok := cache.Peek("bad"); ok {
		t.Fatal("Clear kept a key")
	}
}
