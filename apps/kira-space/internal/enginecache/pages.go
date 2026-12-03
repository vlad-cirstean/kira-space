package enginecache

import (
	"crypto/sha1" //nolint:gosec // a cache key, not a security boundary — matches pages.ts's own sha1 use
	"encoding/hex"
	"encoding/json"
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// DefaultPageBudgetBytes is the default L2 budget (the cache.l2BudgetMb setting default).
const DefaultPageBudgetBytes = 64 * 1024 * 1024

// ReadRequest is the cache-key half of a read request: the fields normalizedRequest hashes, plus ConnectionID and
// Path for DropTarget and DropConnection filtering.
type ReadRequest struct {
	ConnectionID string
	Path         string
	Projection   []string // nil = every column
	Filter       *string
	Sort         *model.SortSpec
	PageSize     int
	Cursor       model.PageCursor
}

func canonicalSort(sort_ *model.SortSpec) *string {
	if sort_ == nil {
		return nil
	}
	var s string
	if sort_.Kind == "text" {
		s = "text:" + sort_.Text
	} else {
		parts := make([]string, len(sort_.Terms))
		for i, t := range sort_.Terms {
			parts[i] = t.Column + ":" + t.Direction
		}
		s = "structured:" + strings.Join(parts, ",")
	}
	return &s
}

// normalizedRequest sorts the projection and canonicalises sort and filter, so re-picking the same columns in another
// order is a cache hit.
type normalizedRequest struct {
	ConnectionID string           `json:"connectionId"`
	Path         string           `json:"path"`
	Projection   []string         `json:"projection"`
	Filter       *string          `json:"filter"`
	Sort         *string          `json:"sort"`
	PageSize     int              `json:"pageSize"`
	Cursor       model.PageCursor `json:"cursor"`
}

// PageCacheKey returns the canonical JSON label of req and its sha1 hex key.
func PageCacheKey(req ReadRequest) (key, label string) {
	var projection []string
	if req.Projection != nil {
		projection = append([]string{}, req.Projection...)
		sort.Strings(projection)
	}
	var filter *string
	if req.Filter != nil && trimmed(*req.Filter) != "" {
		f := trimmed(*req.Filter)
		filter = &f
	}
	norm := normalizedRequest{
		ConnectionID: req.ConnectionID,
		Path:         req.Path,
		Projection:   projection,
		Filter:       filter,
		Sort:         canonicalSort(req.Sort),
		PageSize:     req.PageSize,
		Cursor:       req.Cursor,
	}
	labelBytes, err := json.Marshal(norm)
	if err != nil {
		panic("enginecache: normalizedRequest must always marshal: " + err.Error())
	}
	label = string(labelBytes)
	sum := sha1.Sum(labelBytes) //nolint:gosec
	key = hex.EncodeToString(sum[:])
	return key, label
}

func trimmed(s string) string {
	start, end := 0, len(s)
	for start < end && isSpace(s[start]) {
		start++
	}
	for end > start && isSpace(s[end-1]) {
		end--
	}
	return s[start:end]
}

func isSpace(b byte) bool {
	return b == ' ' || b == '\t' || b == '\n' || b == '\r' || b == '\v' || b == '\f'
}

type pageStore struct {
	hits, misses int
	lru          *ByteLru[page.Page]
}

func newPageStore(warn func(string)) *pageStore {
	return &pageStore{lru: NewByteLru[page.Page](DefaultPageBudgetBytes, warn)}
}

func (s *pageStore) configureBudget(bytes int) { s.lru.SetBudget(bytes) }

func (s *pageStore) get(key string) (page.Page, bool) {
	p, ok := s.lru.Get(key)
	if ok {
		s.hits++
	} else {
		s.misses++
	}
	return p, ok
}

func (s *pageStore) put(key string, req ReadRequest, label string, p page.Page) {
	s.lru.Set(key, p, p.Size(), EntryMeta{ConnectionID: req.ConnectionID, Path: req.Path, Label: label})
}

func (s *pageStore) dropTarget(connectionID, path string) int {
	return s.lru.DeleteWhere(func(m EntryMeta) bool { return m.ConnectionID == connectionID && m.Path == path })
}

func (s *pageStore) dropConnection(connectionID string) int {
	return s.lru.DeleteWhere(func(m EntryMeta) bool { return m.ConnectionID == connectionID })
}

// clear also resets hits and misses: the hit rate reads as "since last clear" in the status bar and Settings.
func (s *pageStore) clear() {
	s.lru.Clear()
	s.hits, s.misses = 0, 0
}

type pageStats struct {
	bytes, budgetBytes, entries, hits, misses int
}

func (s *pageStore) stats() pageStats {
	return pageStats{
		bytes: s.lru.Bytes(), budgetBytes: s.lru.BudgetBytes(), entries: s.lru.Size(),
		hits: s.hits, misses: s.misses,
	}
}
