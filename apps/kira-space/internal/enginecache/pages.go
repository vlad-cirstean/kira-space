package enginecache

import (
	"crypto/sha1" //nolint:gosec // a cache key, not a security boundary — matches pages.ts's own sha1 use
	"encoding/hex"
	"encoding/json"
	"sort"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/bytelru"
)

// DefaultPageBudgetBytes is the default L2 budget (the cache.l2BudgetMb setting default).
const DefaultPageBudgetBytes = 64 * 1024 * 1024

// ReadRequest is the cache-key half of a read: the fields normalizedRequest hashes, plus
// ConnectionID and Path for drop filtering.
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

// normalizedRequest sorts the projection and canonicalises sort and filter, so reordered columns
// hit the cache.
type normalizedRequest struct {
	ConnectionID string           `json:"connectionId"`
	Path         string           `json:"path"`
	Projection   []string         `json:"projection"`
	Filter       *string          `json:"filter"`
	Sort         *string          `json:"sort"`
	PageSize     int              `json:"pageSize"`
	Cursor       model.PageCursor `json:"cursor"`
}

// asciiSpace is the filter trim set; strings.TrimSpace would also trim Unicode space and change
// keys.
const asciiSpace = " \t\n\r\v\f"

// PageCacheKey returns the canonical JSON label of req and its sha1 hex key.
func PageCacheKey(req ReadRequest) (key, label string) {
	var projection []string
	if req.Projection != nil {
		projection = append([]string{}, req.Projection...)
		sort.Strings(projection)
	}
	var filter *string
	if req.Filter != nil && strings.Trim(*req.Filter, asciiSpace) != "" {
		f := strings.Trim(*req.Filter, asciiSpace)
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

type pageStore struct {
	hits, misses int
	lru          *bytelru.LRU[string, page.Page, EntryMeta]
}

func newPageStore(warn func(string)) *pageStore {
	return &pageStore{lru: newLRU[page.Page](DefaultPageBudgetBytes, warn)}
}

// newLRU refuses an entry over half the budget, so one big page evicts nothing.
func newLRU[V any](budget int64, warn func(string)) *bytelru.LRU[string, V, EntryMeta] {
	return bytelru.New[string, V, EntryMeta](bytelru.Options[string, EntryMeta]{
		Budget: budget, MaxShare: 2,
		OnRefuse: func(_ string, b, budget int64, m EntryMeta) { warn(warnMessage(m.Label, b, budget)) },
	})
}

func warnMessage(label string, bytes, budget int64) string {
	return "cache: refusing to store " + label + ": " + strconv.FormatInt(bytes, 10) + " bytes exceeds half the " +
		strconv.FormatInt(budget, 10) + "-byte budget"
}

func (s *pageStore) configureBudget(bytes int) { s.lru.SetBudget(int64(bytes)) }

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
	s.lru.Set(key, p, int64(p.Size()), EntryMeta{ConnectionID: req.ConnectionID, Path: req.Path, Label: label})
}

func (s *pageStore) dropTarget(connectionID, path string) int {
	return s.lru.DeleteWhere(func(m EntryMeta) bool { return m.ConnectionID == connectionID && m.Path == path })
}

func (s *pageStore) dropConnection(connectionID string) int {
	return s.lru.DeleteWhere(func(m EntryMeta) bool { return m.ConnectionID == connectionID })
}

// clear also resets hits and misses: the hit rate reads "since last clear".
func (s *pageStore) clear() {
	s.lru.Clear()
	s.hits, s.misses = 0, 0
}

type pageStats struct {
	bytes, budgetBytes, entries, hits, misses int
}

func (s *pageStore) stats() pageStats {
	return pageStats{
		bytes: int(s.lru.Bytes()), budgetBytes: int(s.lru.Budget()), entries: s.lru.Size(),
		hits: s.hits, misses: s.misses,
	}
}
