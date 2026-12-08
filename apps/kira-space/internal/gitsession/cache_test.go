package gitsession

import (
	"errors"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
)

func diffBody(tag string) porcelain.FileDiffBody {
	return porcelain.FileDiffBody{Kind: porcelain.BodyText, Hunks: []porcelain.DiffHunk{{Heading: tag}}}
}

func TestDiffCache_GetSetRoundTrips(t *testing.T) {
	t.Parallel()
	c := newDiffCache(1 << 20)
	c.set("base", "sha", "a.txt", diffBody("a"), 10)

	body, bytes, ok := c.get("base", "sha", "a.txt")
	if !ok {
		t.Fatal("get: not found, want a hit")
	}
	if body.Hunks[0].Heading != "a" || bytes != 10 {
		t.Fatalf("get = (%+v, %d), want (a, 10)", body, bytes)
	}

	if _, _, ok := c.get("base", "sha", "missing.txt"); ok {
		t.Fatal("get for an unset key: want a miss")
	}
}

func TestDiffCache_EvictsLeastRecentlyUsedFirst(t *testing.T) {
	t.Parallel()
	c := newDiffCache(25)
	c.set("base", "sha", "a.txt", diffBody("a"), 10)
	c.set("base", "sha", "b.txt", diffBody("b"), 10)
	// Touching a.txt makes b.txt the oldest entry though set after a.txt.
	if _, _, ok := c.get("base", "sha", "a.txt"); !ok {
		t.Fatal("get a.txt: want a hit before the touch even matters")
	}
	// Over capacity: b.txt (least recently used) is evicted, not a.txt.
	c.set("base", "sha", "c.txt", diffBody("c"), 10)

	if _, _, ok := c.get("base", "sha", "a.txt"); !ok {
		t.Fatal("a.txt was touched most recently — it must survive eviction")
	}
	if _, _, ok := c.get("base", "sha", "b.txt"); ok {
		t.Fatal("b.txt was the least-recently-used entry — it must have been evicted")
	}
	if _, _, ok := c.get("base", "sha", "c.txt"); !ok {
		t.Fatal("c.txt was just set — it must still be present")
	}
}

func TestDiffCache_ReSettingAnExistingKeyMovesItToMostRecentlyUsed(t *testing.T) {
	t.Parallel()
	c := newDiffCache(25)
	c.set("base", "sha", "a.txt", diffBody("a1"), 10)
	c.set("base", "sha", "b.txt", diffBody("b"), 10)
	// Re-setting a.txt moves it to most-recently-used, like get().
	c.set("base", "sha", "a.txt", diffBody("a2"), 10)
	c.set("base", "sha", "c.txt", diffBody("c"), 10)

	if _, _, ok := c.get("base", "sha", "b.txt"); ok {
		t.Fatal("b.txt must have been evicted — a.txt's re-set should have outranked it")
	}
	body, _, ok := c.get("base", "sha", "a.txt")
	if !ok {
		t.Fatal("a.txt must still be present")
	}
	if body.Hunks[0].Heading != "a2" {
		t.Fatalf("a.txt body = %q, want the re-set value a2 (not the stale a1)", body.Hunks[0].Heading)
	}
}

func TestDiffCache_OversizedPatchKeepsOthers(t *testing.T) {
	t.Parallel()
	c := newDiffCache(25)
	c.set("base", "sha", "a.txt", diffBody("a"), 10)
	c.set("base", "sha", "b.txt", diffBody("b"), 10)
	c.set("base", "sha", "huge.txt", diffBody("huge"), 26)

	if _, _, ok := c.get("base", "sha", "huge.txt"); ok {
		t.Fatal("huge.txt is over the whole budget: it must not be cached")
	}
	for _, f := range []string{"a.txt", "b.txt"} {
		if _, _, ok := c.get("base", "sha", f); !ok {
			t.Fatalf("%s must survive an oversized patch", f)
		}
	}
}

func TestDiffCache_ClearDropsEverything(t *testing.T) {
	t.Parallel()
	c := newDiffCache(1 << 20)
	c.set("base", "sha", "a.txt", diffBody("a"), 10)
	c.set("base", "sha", "b.txt", diffBody("b"), 10)

	c.clear()

	if _, _, ok := c.get("base", "sha", "a.txt"); ok {
		t.Fatal("a.txt: want a miss after clear()")
	}
	if _, _, ok := c.get("base", "sha", "b.txt"); ok {
		t.Fatal("b.txt: want a miss after clear()")
	}
	c.set("base", "sha", "c.txt", diffBody("c"), 10)
	if _, _, ok := c.get("base", "sha", "c.txt"); !ok {
		t.Fatal("c.txt: want a hit — the cache must work after clear()")
	}
}

// entryMeta: a value lives entryMetaTTL, a write drops it, a failed read is not stored.
func TestEntryMeta_TTLDropAndErrors(t *testing.T) {
	t.Parallel()
	m := newEntryMeta()
	now := time.Unix(1000, 0)
	m.now = func() time.Time { return now }
	loads := 0
	load := func() (string, error) { loads++; return "v", nil }

	for range 3 {
		if v, err := metaGet(m, "k", load); err != nil || v != "v" {
			t.Fatalf("metaGet = %q, %v", v, err)
		}
	}
	if loads != 1 {
		t.Fatalf("loads within TTL = %d, want 1", loads)
	}
	now = now.Add(entryMetaTTL)
	metaGet(m, "k", load) //nolint:errcheck
	if loads != 2 {
		t.Fatalf("loads after TTL = %d, want 2", loads)
	}
	m.drop()
	metaGet(m, "k", load) //nolint:errcheck
	if loads != 3 {
		t.Fatalf("loads after drop = %d, want 3", loads)
	}

	fails := 0
	failing := func() (string, error) { fails++; return "", errors.New("boom") }
	for range 2 {
		if _, err := metaGet(m, "bad", failing); err == nil {
			t.Fatal("want the load error")
		}
	}
	if fails != 2 {
		t.Fatalf("failed loads = %d, want 2 (errors never cache)", fails)
	}
}
