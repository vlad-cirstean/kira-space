package gitsession

import (
	"sync"

	"github.com/jellydator/ttlcache/v3"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/internal/bytelru"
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
	c *ttlcache.Cache[detailCacheKey, porcelain.CommitDetail]
}

func newDetailCache() *detailCache {
	c := ttlcache.New[detailCacheKey, porcelain.CommitDetail](ttlcache.WithCapacity[detailCacheKey, porcelain.CommitDetail](detailCacheCap))
	return &detailCache{c: c}
}

func (c *detailCache) get(sha string, parentIndex int) (porcelain.CommitDetail, bool) {
	it := c.c.Get(detailCacheKey{sha, parentIndex})
	if it == nil {
		var zero porcelain.CommitDetail
		return zero, false
	}
	return it.Value(), true
}

func (c *detailCache) set(sha string, parentIndex int, v porcelain.CommitDetail) {
	c.c.Set(detailCacheKey{sha, parentIndex}, v, ttlcache.DefaultTTL)
}

// dropAll evicts every entry on refsChanged, before the fan-out like Walk's stale mark.
func (c *detailCache) dropAll() {
	c.c.DeleteAll()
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

// branchListCache keeps the lean branch list until refs change.
type branchListCache = valueCache[[]porcelain.BranchListRow]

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
	c *ttlcache.Cache[mergeBaseCacheKey, mergeBaseCacheValue]
}

func newMergeBaseCache() *mergeBaseCache {
	c := ttlcache.New[mergeBaseCacheKey, mergeBaseCacheValue](ttlcache.WithCapacity[mergeBaseCacheKey, mergeBaseCacheValue](mergeBaseCacheCap))
	return &mergeBaseCache{c: c}
}

func (c *mergeBaseCache) get(base, branch string) (mergeBaseCacheValue, bool) {
	it := c.c.Get(mergeBaseCacheKey{base, branch})
	if it == nil {
		var zero mergeBaseCacheValue
		return zero, false
	}
	return it.Value(), true
}

func (c *mergeBaseCache) set(base, branch string, v mergeBaseCacheValue) {
	c.c.Set(mergeBaseCacheKey{base, branch}, v, ttlcache.DefaultTTL)
}

// dropAll evicts every entry on refsChanged and invalidateAfterWrite, before the fan-out.
func (c *mergeBaseCache) dropAll() {
	c.c.DeleteAll()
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
// oids and path fix a patch. A patch over the whole budget is not cached and evicts nothing.
type diffCache struct {
	mu  sync.Mutex
	lru *bytelru.LRU[diffCacheKey, diffCacheEntry, struct{}]
}

func newDiffCache(capacityBytes int64) *diffCache {
	return &diffCache{lru: bytelru.New[diffCacheKey, diffCacheEntry, struct{}](
		bytelru.Options[diffCacheKey, struct{}]{Budget: capacityBytes, MaxShare: 1})}
}

func (c *diffCache) get(baseSHA, sha, path string) (porcelain.FileDiffBody, int64, bool) {
	c.mu.Lock()
	defer c.mu.Unlock()
	e, ok := c.lru.Get(diffCacheKey{baseSHA, sha, path})
	return e.body, e.bytes, ok
}

func (c *diffCache) set(baseSHA, sha, path string, body porcelain.FileDiffBody, bytes int64) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.lru.Set(diffCacheKey{baseSHA, sha, path}, diffCacheEntry{body: body, bytes: bytes}, bytes, struct{}{})
}

// clear drops every entry on RepoEntry.teardown.
func (c *diffCache) clear() {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.lru.Clear()
}
