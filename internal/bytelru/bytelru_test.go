package bytelru

import (
	"testing"
	"time"
)

type meta struct{ conn, label string }

func newLRU(budget int64, o Options[string, meta]) *LRU[string, string, meta] {
	o.Budget = budget
	return New[string, string, meta](o)
}

func TestEvictsOldestOnceBudgetExceeded(t *testing.T) {
	l := newLRU(100, Options[string, meta]{})
	l.Set("a", "a", 40, meta{})
	l.Set("b", "b", 40, meta{})
	// 120 > 100 evicts the oldest, a.
	l.Set("c", "c", 40, meta{})
	if l.Bytes() > 100 {
		t.Errorf("bytes = %d, want <= 100", l.Bytes())
	}
	if _, ok := l.Get("a"); ok {
		t.Error("a should have been evicted")
	}
	if v, ok := l.Get("b"); !ok || v != "b" {
		t.Errorf("b = %q, %v, want b, true", v, ok)
	}
	if v, ok := l.Get("c"); !ok || v != "c" {
		t.Errorf("c = %q, %v, want c, true", v, ok)
	}
}

func TestGetTouchesEntry(t *testing.T) {
	l := newLRU(100, Options[string, meta]{})
	l.Set("a", "a", 40, meta{})
	l.Set("b", "b", 40, meta{})
	l.Get("a")
	// This evicts b, not a.
	l.Set("c", "c", 40, meta{})
	if _, ok := l.Get("a"); !ok {
		t.Error("a was touched, so it should survive")
	}
	if _, ok := l.Get("b"); ok {
		t.Error("b should have been evicted, not a")
	}
}

func TestMaxShareRefusesAndEvictsNothing(t *testing.T) {
	var refused string
	l := newLRU(100, Options[string, meta]{MaxShare: 2, OnRefuse: func(k string, b, budget int64, m meta) {
		refused = k + ":" + m.label
		if b != 51 || budget != 100 {
			t.Errorf("OnRefuse bytes=%d budget=%d, want 51, 100", b, budget)
		}
	}})
	l.Set("small", "s", 40, meta{})
	if l.Set("huge", "h", 51, meta{label: "huge"}) { // > 100/2
		t.Error("Set over half the budget: want false")
	}
	if _, ok := l.Get("huge"); ok || l.Size() != 1 || l.Bytes() != 40 {
		t.Errorf("size=%d bytes=%d, want the small entry only", l.Size(), l.Bytes())
	}
	if refused != "huge:huge" {
		t.Errorf("OnRefuse = %q, want huge:huge", refused)
	}
}

func TestMaxShareOneRefusesOnlyOverWholeBudget(t *testing.T) {
	l := newLRU(100, Options[string, meta]{MaxShare: 1})
	l.Set("a", "a", 60, meta{})
	if l.Set("big", "b", 101, meta{}) {
		t.Error("Set over the whole budget: want false")
	}
	if _, ok := l.Get("a"); !ok {
		t.Error("a must survive a refused oversize Set")
	}
	if !l.Set("full", "f", 100, meta{}) {
		t.Error("Set at exactly the budget: want true")
	}
	if _, ok := l.Get("a"); ok {
		t.Error("a should be evicted to fit the full entry")
	}
}

func TestKeepNewestKeepsLoneOversizedEntry(t *testing.T) {
	l := newLRU(100, Options[string, meta]{KeepNewest: true})
	l.Set("a", "a", 40, meta{})
	l.Set("big", "b", 150, meta{})
	if _, ok := l.Get("a"); ok {
		t.Error("a should be evicted by the oversized newest entry")
	}
	if _, ok := l.Get("big"); !ok || l.Size() != 1 {
		t.Errorf("size=%d, want the oversized entry kept alone", l.Size())
	}
	l.Set("c", "c", 10, meta{})
	if _, ok := l.Get("big"); ok {
		t.Error("big is no longer the newest, so it goes")
	}
}

func TestDeleteWhere(t *testing.T) {
	l := newLRU(1000, Options[string, meta]{})
	l.Set("a", "a", 10, meta{conn: "conn1"})
	l.Set("b", "b", 10, meta{conn: "conn2"})
	if removed := l.DeleteWhere(func(m meta) bool { return m.conn == "conn1" }); removed != 1 {
		t.Errorf("removed = %d, want 1", removed)
	}
	if l.Size() != 1 || l.Bytes() != 10 {
		t.Errorf("size=%d bytes=%d, want 1, 10", l.Size(), l.Bytes())
	}
	if _, ok := l.Get("a"); ok {
		t.Error("a should have been removed")
	}
}

func TestUpdateKeepsPositionAndTimestamp(t *testing.T) {
	l := newLRU(100, Options[string, meta]{})
	l.Set("a", "a", 40, meta{})
	time.Sleep(2 * time.Millisecond)
	l.Set("b", "b", 40, meta{})
	at := l.Entries()[0].At

	if !l.Update("a", "a-updated", 40) {
		t.Fatal("Update: want true for an existing key")
	}
	after := l.Entries()
	if after[0].Key != "a" || after[0].Value != "a-updated" || !after[0].At.Equal(at) {
		t.Errorf("entries after Update = %+v, want a first, new value, same At", after)
	}
	l.Set("c", "c", 40, meta{})
	if _, ok := l.Get("a"); ok {
		t.Error("a should be evicted as the oldest: Update must not promote it")
	}
	if l.Update("missing", "x", 10) {
		t.Error("Update on a missing key: want false")
	}
}

func TestSetBudgetShrinksImmediately(t *testing.T) {
	l := newLRU(1000, Options[string, meta]{})
	l.Set("a", "a", 400, meta{})
	l.Set("b", "b", 400, meta{})
	l.SetBudget(500)
	if l.Bytes() > 500 {
		t.Errorf("bytes = %d, want <= 500", l.Bytes())
	}
	if _, ok := l.Get("a"); ok {
		t.Error("a should have been evicted")
	}
	if _, ok := l.Get("b"); !ok {
		t.Error("b should remain")
	}
}
