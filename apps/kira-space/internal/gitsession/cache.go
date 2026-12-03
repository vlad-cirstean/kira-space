package gitsession

import (
	"container/list"
	"sync"

	lru "github.com/hashicorp/golang-lru/v2"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
)

// detailCacheCap is upstream's 64-entry cap.
const detailCacheCap = 64

// diffCacheCapBytes is upstream's 4 MiB cap, counted in bytes, not entries.
const diffCacheCapBytes = 4 << 20

type detailCacheKey struct {
	sha         string
	parentIndex int
}

// detailCache caches commit.detail by <sha>:<parentIndex>, LRU by count.
type detailCache struct {
	c *lru.Cache[detailCacheKey, porcelain.CommitDetail]
}

func newDetailCache() *detailCache {
	c, _ := lru.New[detailCacheKey, porcelain.CommitDetail](detailCacheCap) // only errs on size <= 0
	return &detailCache{c: c}
}

func (c *detailCache) get(sha string, parentIndex int) (porcelain.CommitDetail, bool) {
	return c.c.Get(detailCacheKey{sha, parentIndex})
}

func (c *detailCache) set(sha string, parentIndex int, v porcelain.CommitDetail) {
	c.c.Add(detailCacheKey{sha, parentIndex}, v)
}

// dropAll evicts every entry on refsChanged, before the fan-out like Walk's stale mark.
func (c *detailCache) dropAll() {
	c.c.Purge()
}

// valueCache holds one value per repo, dropped on refsChanged before the fan-out; preflight and
// writes never read it.
type valueCache[T any] struct {
	mu    sync.Mutex
	value T
	valid bool
}

func newValueCache[T any]() *valueCache[T] { return &valueCache[T]{} }

func (c *valueCache[T]) get() (T, bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	if !c.valid {
		var zero T
		return zero, false
	}
	return c.value, true
}

func (c *valueCache[T]) set(v T) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.value = v
	c.valid = true
}

func (c *valueCache[T]) drop() {
	c.mu.Lock()
	defer c.mu.Unlock()
	var zero T
	c.value = zero
	c.valid = false
}

type refsCache = valueCache[RefsResult]

func newRefsCache() *refsCache { return newValueCache[RefsResult]() }

// mergeBaseCacheCap mirrors detailCacheCap: results are small and fixed-size.
const mergeBaseCacheCap = 64

type mergeBaseCacheKey struct {
	base   string
	branch string
}

type mergeBaseCacheValue struct {
	sha string
	ok  bool // false: exit 1, unrelated histories, cacheable
}

// mergeBaseCache caches `git merge-base` by ref-name pair, not sha, so ref moves change results;
// LRU, dropped on refsChanged.
type mergeBaseCache struct {
	c *lru.Cache[mergeBaseCacheKey, mergeBaseCacheValue]
}

func newMergeBaseCache() *mergeBaseCache {
	c, _ := lru.New[mergeBaseCacheKey, mergeBaseCacheValue](mergeBaseCacheCap) // only errs on size <= 0
	return &mergeBaseCache{c: c}
}

func (c *mergeBaseCache) get(base, branch string) (mergeBaseCacheValue, bool) {
	return c.c.Get(mergeBaseCacheKey{base, branch})
}

func (c *mergeBaseCache) set(base, branch string, v mergeBaseCacheValue) {
	c.c.Add(mergeBaseCacheKey{base, branch}, v)
}

// dropAll evicts every entry on refsChanged and invalidateAfterWrite, before the fan-out.
func (c *mergeBaseCache) dropAll() {
	c.c.Purge()
}

type diffCacheKey struct {
	baseSHA string // "" for a root commit
	sha     string
	path    string
}

type diffCacheEntry struct {
	body  porcelain.FileDiffBody
	bytes int64 // raw patch byte length, the accounting unit
}

// diffCache caches a patch by <baseSha>:<sha>:<path>, LRU by total bytes, never invalidated: tree
// oids and path fix a patch.
type diffCache struct {
	mu       sync.Mutex
	capacity int64
	total    int64
	order    *list.List // front is least recently used
	elems    map[diffCacheKey]*list.Element
	byKey    map[diffCacheKey]diffCacheEntry
}

func newDiffCache(capacityBytes int64) *diffCache {
	return &diffCache{
		capacity: capacityBytes,
		order:    list.New(),
		elems:    make(map[diffCacheKey]*list.Element),
		byKey:    make(map[diffCacheKey]diffCacheEntry),
	}
}

func (c *diffCache) get(baseSHA, sha, path string) (porcelain.FileDiffBody, int64, bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	key := diffCacheKey{baseSHA, sha, path}
	e, ok := c.byKey[key]
	if !ok {
		return porcelain.FileDiffBody{}, 0, false
	}
	c.touchLocked(key)
	return e.body, e.bytes, true
}

func (c *diffCache) set(baseSHA, sha, path string, body porcelain.FileDiffBody, bytes int64) {
	c.mu.Lock()
	defer c.mu.Unlock()
	key := diffCacheKey{baseSHA, sha, path}
	if existing, ok := c.byKey[key]; ok {
		c.total -= existing.bytes
		c.removeFromOrderLocked(key)
	}
	c.byKey[key] = diffCacheEntry{body: body, bytes: bytes}
	c.elems[key] = c.order.PushBack(key)
	c.total += bytes
	for c.total > c.capacity && c.order.Len() > 0 {
		front := c.order.Front()
		oldest := front.Value.(diffCacheKey)
		c.order.Remove(front)
		delete(c.elems, oldest)
		c.total -= c.byKey[oldest].bytes
		delete(c.byKey, oldest)
	}
}

// clear drops every entry on RepoEntry.teardown.
func (c *diffCache) clear() {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.order = list.New()
	c.elems = make(map[diffCacheKey]*list.Element)
	c.total = 0
	c.byKey = make(map[diffCacheKey]diffCacheEntry)
}

func (c *diffCache) touchLocked(key diffCacheKey) {
	if elem, ok := c.elems[key]; ok {
		c.order.MoveToBack(elem)
	}
}

func (c *diffCache) removeFromOrderLocked(key diffCacheKey) {
	if elem, ok := c.elems[key]; ok {
		c.order.Remove(elem)
		delete(c.elems, key)
	}
}
