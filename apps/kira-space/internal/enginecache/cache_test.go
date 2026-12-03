package enginecache

import (
	"strconv"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)


func fakePage(byteSize int) page.Page {
	return page.TabularPage{ByteSize: byteSize}
}

func TestCache_L2NeverExceedsBudgetAfterEviction(t *testing.T) {
	c := NewCache(1000, nil)
	req := ReadRequest{ConnectionID: "conn", Path: "database:kira_test/schema:app/table:big_rows"}
	for i := 0; i < 20; i++ {
		key, label := PageCacheKey(ReadRequest{ConnectionID: req.ConnectionID, Path: req.Path, Cursor: pageOffsetCursor(i)})
		c.StorePage(key, label, req, fakePage(200))
	}
	stats := c.Stats()
	if stats.L2Bytes > 1000 {
		t.Errorf("L2Bytes = %d, want <= 1000", stats.L2Bytes)
	}
	if stats.L2Entries >= 20 {
		t.Errorf("L2Entries = %d, want < 20", stats.L2Entries)
	}
}

func TestCache_L3BoundedAtExactly2048Entries(t *testing.T) {
	c := NewCache(DefaultPageBudgetBytes, nil)
	const combos = 2500
	for i := 0; i < combos; i++ {
		filter := filterFor(i)
		c.StoreCount("conn", "database:kira_test/schema:app/table:order_items", &filter, 3, true)
	}
	if got := c.Stats().L3Entries; got != 2048 {
		t.Errorf("L3Entries = %d, want 2048", got)
	}
}

func TestCache_InvalidateAfterMutation_DropsPagesButOnlyStalesCounts(t *testing.T) {
	const connID, path = "conn", "database:kira_test/schema:app/table:order_items"
	filter := "status = 'open'"

	c := NewCache(DefaultPageBudgetBytes, nil)
	req := ReadRequest{ConnectionID: connID, Path: path, Cursor: pageOffsetCursor(0)}
	key, label := PageCacheKey(req)
	c.StorePage(key, label, req, fakePage(10))
	c.StoreCount(connID, path, &filter, 42, true)

	c.InvalidateAfterMutation(connID, path)

	if _, ok := c.ReadPage(key); ok {
		t.Error("InvalidateAfterMutation must drop the target's pages")
	}
	entry, ok := c.Count(connID, path, &filter)
	if !ok {
		t.Fatal("InvalidateAfterMutation must not drop the target's counts")
	}
	if entry.Value != 42 || !entry.Stale {
		t.Errorf("Count() = %+v, want value=42 stale=true", entry)
	}
}

func TestCache_InvalidateAfterMutation_DoesNotPromoteAStaleFlipInEvictionOrder(t *testing.T) {
	const connID, staleTarget = "conn", "database:kira_test/schema:app/table:stale_me"
	c := NewCache(DefaultPageBudgetBytes, nil)

	// Fill L3 to exactly its 2048-entry budget: staleTarget first (so it starts as the oldest —
	// the first one due for eviction), then 2047 more to fill the rest.
	c.StoreCount(connID, staleTarget, nil, 1, true)
	for i := 0; i < 2047; i++ {
		filter := filterFor(i)
		c.StoreCount("other-conn", "database:kira_test/schema:app/table:filler", &filter, 2, true)
	}
	if got := c.Stats().L3Entries; got != 2048 {
		t.Fatalf("L3Entries = %d, want 2048 before invalidate", got)
	}

	// A local mutation against staleTarget marks it stale — no genuine new activity on it.
	c.InvalidateAfterMutation(connID, staleTarget)

	filter := filterFor(9999)
	c.StoreCount("other-conn", "database:kira_test/schema:app/table:filler", &filter, 2, true)

	if _, ok := c.Count(connID, staleTarget, nil); ok {
		t.Error("staleTarget should have been evicted as the oldest entry — marking it stale must not have promoted it")
	}
}

func filterFor(i int) string {
	return "(1=1) OR (0=" + strconv.Itoa(i) + ")"
}

func pageOffsetCursor(offset int) model.PageCursor {
	return model.PageCursor{Mode: "offset", Offset: offset}
}
