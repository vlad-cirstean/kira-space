package tree_test

import (
	"context"
	"encoding/json"
	"errors"
	"github.com/kirathecat/kira-studio/internal/kiratime"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/tree"
)

type fakeStates struct {
	status map[string]string
	since  map[string]int64
}

func (f *fakeStates) StateOf(connectionID string) model.ConnectionState {
	return model.ConnectionState{
		ConnectionID: connectionID,
		Status:       f.status[connectionID],
		Since:        f.since[connectionID],
	}
}

type fakeBackend struct {
	childrenN      atomic.Int64
	schemaColumnsN atomic.Int64
	keyTypesN      atomic.Int64
	// childrenErr, when set, makes the next Children call fail instead of answering — used by
	// TestStalePayloadIsNotDropped to prove a failed re-fetch never destroys the stale cache row.
	childrenErr error
	childrenMidFlight func()
}

func (b *fakeBackend) Children(ctx context.Context, connectionID string, path model.NodePath) (adapters.TreeChildren, error) {
	b.childrenN.Add(1)
	if b.childrenErr != nil {
		return adapters.TreeChildren{}, b.childrenErr
	}
	nodes := []model.TreeNode{{Kind: "table", Name: "x", Path: "table:x", HasChildren: false}}
	last := path.Segments[len(path.Segments)-1]
	if b.childrenMidFlight != nil {
		b.childrenMidFlight()
	}
	if strings.HasPrefix(last.Name, "trunc-") {
		t := true
		return adapters.TreeChildren{Nodes: nodes, Truncated: &t}, nil
	}
	return adapters.TreeChildren{Nodes: nodes}, nil
}

func (b *fakeBackend) Describe(ctx context.Context, connectionID string, path model.NodePath, tabID *string) (model.ObjectMeta, error) {
	return model.ObjectMeta{}, nil
}

func (b *fakeBackend) Definition(ctx context.Context, connectionID string, path model.NodePath, tabID *string) (model.ObjectDefinition, error) {
	return model.ObjectDefinition{}, nil
}

func (b *fakeBackend) SchemaColumns(ctx context.Context, connectionID string, path model.NodePath) ([]model.RelationColumns, error) {
	b.schemaColumnsN.Add(1)
	return []model.RelationColumns{
		{Name: "x", Kind: "table", Columns: []model.ColumnMeta{{Name: "id", Position: 1, DataType: "integer"}}},
	}, nil
}

// KeyTypes echoes each path's own last segment name as its "type" — enough for a caller to check
// order preservation without this fake needing to understand redis's real type vocabulary.
func (b *fakeBackend) KeyTypes(ctx context.Context, connectionID string, paths []model.NodePath) ([]string, error) {
	b.keyTypesN.Add(1)
	out := make([]string, len(paths))
	for i, p := range paths {
		out[i] = p.Segments[len(p.Segments)-1].Name
	}
	return out, nil
}

type harness struct {
	svc     *tree.Service
	repos   *repos.Repos
	backend *fakeBackend
	fake    *fakeStates
}

func newHarness(t *testing.T) *harness {
	t.Helper()
	t.Setenv("KIRA_SPACE_HOME", t.TempDir())
	db, err := storage.Open()
	if err != nil {
		t.Fatalf("storage.Open: %v", err)
	}
	t.Cleanup(func() { _ = db.Close() })

	r, err := repos.New(db.DB)
	if err != nil {
		t.Fatalf("repos.New: %v", err)
	}
	t.Cleanup(func() { _ = r.Close() })

	fake := &fakeStates{status: map[string]string{}, since: map[string]int64{}}
	backend := &fakeBackend{}
	svc := tree.New(r.Connections, r.Metadata, backend, fake)
	return &harness{svc: svc, repos: r, backend: backend, fake: fake}
}

// seedConnection inserts a bare connection row so requireConnected's not-connected fallback has
// a real name to read.
func (h *harness) seedConnection(t *testing.T, id, name string) {
	t.Helper()
	now := kiratime.NowMs()
	if _, err := h.repos.Connections.DB.Exec(
		`INSERT INTO connections (id, name, kind, color, mode, read_only, created_at, updated_at, sort_order)
		 VALUES (?, ?, ?, 'blue', 'fields', 0, ?, ?, 0)`,
		id, name, "kafka", now, now,
	); err != nil {
		t.Fatalf("seed connection: %v", err)
	}
	h.fake.status[id] = "connected"
}

func (h *harness) advanceSince(t *testing.T, id string) {
	t.Helper()
	time.Sleep(5 * time.Millisecond)
	h.fake.since[id] = time.Now().UnixMilli()
}

func requestCount(t *testing.T, h *harness, op string) int {
	t.Helper()
	switch op {
	case "adapter:children":
		return int(h.backend.childrenN.Load())
	case "adapter:schemaColumns":
		return int(h.backend.schemaColumnsN.Load())
	default:
		t.Fatalf("requestCount: unsupported op %q", op)
		return 0
	}
}

func TestSchemaMismatchDropsRow(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})

	if err := h.repos.Metadata.Put("c1", path, "children", json.RawMessage(`[{"kind":"nonsense"}]`)); err != nil {
		t.Fatalf("seed bad row: %v", err)
	}

	result, err := h.svc.Children(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("Children: %v", err)
	}
	if result.Source != "server" {
		t.Errorf("Source = %q, want server (the bad cache row must be treated as a miss)", result.Source)
	}
	if got, _, _ := h.repos.Metadata.Get("c1", path, "children"); string(got) == `[{"kind":"nonsense"}]` {
		t.Errorf("bad cache row survived: %s", got)
	}
}

func TestTruncatedRefreshDropsOlderCompleteRow(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "trunc-app"}})
	if err := h.repos.Metadata.Put("c1", path, "children",
		json.RawMessage(`[{"kind":"table","name":"x","path":"table:x","hasChildren":false}]`),
	); err != nil {
		t.Fatalf("seed complete row: %v", err)
	}

	if _, err := h.svc.Children(context.Background(), "c1", path, true); err != nil {
		t.Fatalf("Children (truncated refresh): %v", err)
	}
	if got, _, _ := h.repos.Metadata.Get("c1", path, "children"); got != nil {
		t.Errorf("older complete row survived a truncated refresh: %s", got)
	}

	// The next ordinary (non-refresh) load must go to the server, not serve the dropped row.
	before := requestCount(t, h, "adapter:children")
	if _, err := h.svc.Children(context.Background(), "c1", path, false); err != nil {
		t.Fatalf("Children (post-drop): %v", err)
	}
	if requestCount(t, h, "adapter:children") != before+1 {
		t.Errorf("post-drop load did not go to the server")
	}
}


func TestSchemaColumnsMissThenCacheHit(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}, {Kind: "schema", Name: "s1"}})

	result, err := h.svc.SchemaColumns(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("SchemaColumns: %v", err)
	}
	if result.Source != "server" || len(result.Relations) != 1 {
		t.Fatalf("first call: got %+v, want one relation from the server", result)
	}
	if got := requestCount(t, h, "adapter:schemaColumns"); got != 1 {
		t.Fatalf("backend calls after first load = %d, want 1", got)
	}

	result, err = h.svc.SchemaColumns(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("SchemaColumns (cached): %v", err)
	}
	if result.Source != "cache" {
		t.Errorf("second call: Source = %q, want cache", result.Source)
	}
	if got := requestCount(t, h, "adapter:schemaColumns"); got != 1 {
		t.Errorf("backend calls after cached load = %d, want still 1 (no backend call)", got)
	}
}

func TestSchemaColumnsCacheHitNeedsNoConnection(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})

	if _, err := h.svc.SchemaColumns(context.Background(), "c1", path, false); err != nil {
		t.Fatalf("warm the cache: %v", err)
	}

	// F7's own property: a cache hit is served before the connection is even checked.
	h.fake.status["c1"] = "disconnected"
	result, err := h.svc.SchemaColumns(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("SchemaColumns while disconnected: %v", err)
	}
	if result.Source != "cache" {
		t.Errorf("Source = %q, want cache (readable with no live connection)", result.Source)
	}
}

func TestSchemaColumnsRefreshBypassesCache(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})

	if _, err := h.svc.SchemaColumns(context.Background(), "c1", path, false); err != nil {
		t.Fatalf("warm the cache: %v", err)
	}
	result, err := h.svc.SchemaColumns(context.Background(), "c1", path, true)
	if err != nil {
		t.Fatalf("SchemaColumns (refresh): %v", err)
	}
	if result.Source != "server" {
		t.Errorf("Source = %q, want server (refresh must bypass the cache)", result.Source)
	}
	if got := requestCount(t, h, "adapter:schemaColumns"); got != 2 {
		t.Errorf("backend calls after refresh = %d, want 2", got)
	}
}

func TestSchemaColumnsInvalidPayloadDroppedAndRefetched(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})

	if err := h.repos.Metadata.Put("c1", path, "columns", json.RawMessage(`[{"kind":"nonsense"}]`)); err != nil {
		t.Fatalf("seed bad row: %v", err)
	}

	result, err := h.svc.SchemaColumns(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("SchemaColumns: %v", err)
	}
	if result.Source != "server" {
		t.Errorf("Source = %q, want server (an invalid cached payload must be treated as a miss)", result.Source)
	}
	if got, _, _ := h.repos.Metadata.Get("c1", path, "columns"); string(got) == `[{"kind":"nonsense"}]` {
		t.Errorf("bad cache row survived: %s", got)
	}
}

func TestSchemaColumnsInvalidateClears(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})

	if _, err := h.svc.SchemaColumns(context.Background(), "c1", path, false); err != nil {
		t.Fatalf("warm the cache: %v", err)
	}
	if err := h.svc.Invalidate("c1", nil); err != nil {
		t.Fatalf("Invalidate: %v", err)
	}
	result, err := h.svc.SchemaColumns(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("SchemaColumns (post-invalidate): %v", err)
	}
	if result.Source != "server" {
		t.Errorf("Source = %q, want server (Invalidate must have cleared the cache)", result.Source)
	}
}

func TestChildrenAndSchemaColumnsShareOneRow(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})

	if _, err := h.svc.Children(context.Background(), "c1", path, false); err != nil {
		t.Fatalf("Children: %v", err)
	}
	if _, err := h.svc.SchemaColumns(context.Background(), "c1", path, false); err != nil {
		t.Fatalf("SchemaColumns: %v", err)
	}

	var rowCount int
	if err := h.repos.Metadata.DB.QueryRow(
		`SELECT COUNT(*) FROM connection_metadata_cache WHERE connection_id = ? AND path = ?`, "c1", path,
	).Scan(&rowCount); err != nil {
		t.Fatalf("count rows: %v", err)
	}
	if rowCount != 1 {
		t.Fatalf("metadata_cache rows for (c1, %q) = %d, want 1 (children and columns must share one row)", path, rowCount)
	}

	// Both kinds must still read back correctly out of that one shared row.
	childrenResult, err := h.svc.Children(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("Children (after sharing the row): %v", err)
	}
	if childrenResult.Source != "cache" {
		t.Errorf("Children Source = %q, want cache", childrenResult.Source)
	}
	columnsResult, err := h.svc.SchemaColumns(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("SchemaColumns (after sharing the row): %v", err)
	}
	if columnsResult.Source != "cache" || len(columnsResult.Relations) != 1 {
		t.Errorf("SchemaColumns after sharing the row = %+v, want a cached single relation", columnsResult)
	}
}


func TestFreshCacheHitIsServedWhileConnected(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})

	result, err := h.svc.Children(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("Children (miss): %v", err)
	}
	if result.Source != "server" {
		t.Fatalf("first call: Source = %q, want server", result.Source)
	}
	if got := requestCount(t, h, "adapter:children"); got != 1 {
		t.Fatalf("backend calls after first load = %d, want 1", got)
	}

	result, err = h.svc.Children(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("Children (cached): %v", err)
	}
	if result.Source != "cache" {
		t.Errorf("second call: Source = %q, want cache", result.Source)
	}
	if got := requestCount(t, h, "adapter:children"); got != 1 {
		t.Errorf("backend calls after cached load = %d, want still 1 (no backend call)", got)
	}
}

func TestPayloadOlderThanTheConnectionIsRefetched(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})

	if _, err := h.svc.Children(context.Background(), "c1", path, false); err != nil {
		t.Fatalf("seed payload: %v", err)
	}
	before := requestCount(t, h, "adapter:children")

	h.advanceSince(t, "c1") // the connection is (re-)established after the payload above was written

	result, err := h.svc.Children(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("Children: %v", err)
	}
	if result.Source != "server" {
		t.Errorf("Source = %q, want server (a payload older than the connection's epoch must be stale)", result.Source)
	}
	if got := requestCount(t, h, "adapter:children"); got != before+1 {
		t.Errorf("backend calls = %d, want %d", got, before+1)
	}
}

func TestRefetchRewritesFreshnessAndTheNextReadHits(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})

	if _, err := h.svc.Children(context.Background(), "c1", path, false); err != nil {
		t.Fatalf("seed payload: %v", err)
	}
	h.advanceSince(t, "c1")
	before := requestCount(t, h, "adapter:children")

	result, err := h.svc.Children(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("Children (stale, re-fetches): %v", err)
	}
	if result.Source != "server" {
		t.Fatalf("first post-epoch call: Source = %q, want server", result.Source)
	}
	if got := requestCount(t, h, "adapter:children"); got != before+1 {
		t.Fatalf("backend calls after re-fetch = %d, want %d", got, before+1)
	}

	result, err = h.svc.Children(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("Children (should be fresh now): %v", err)
	}
	if result.Source != "cache" {
		t.Errorf("second post-epoch call: Source = %q, want cache", result.Source)
	}
	if got := requestCount(t, h, "adapter:children"); got != before+1 {
		t.Errorf("backend calls after second read = %d, want still %d (no second re-fetch)", got, before+1)
	}
}

func TestStalePayloadIsStillServedWhileDisconnected(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})

	if _, err := h.svc.Children(context.Background(), "c1", path, false); err != nil {
		t.Fatalf("seed payload: %v", err)
	}
	h.advanceSince(t, "c1") // would make it stale if anything were still connected

	h.fake.status["c1"] = "disconnected"
	before := requestCount(t, h, "adapter:children")
	result, err := h.svc.Children(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("Children while disconnected: %v", err)
	}
	if result.Source != "cache" {
		t.Errorf("Source = %q, want cache (no floor applies while disconnected)", result.Source)
	}
	if got := requestCount(t, h, "adapter:children"); got != before {
		t.Errorf("backend was called while disconnected: %d new call(s)", got-before)
	}
}

func TestStalePayloadIsNotDropped(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})

	if _, err := h.svc.Children(context.Background(), "c1", path, false); err != nil {
		t.Fatalf("seed payload: %v", err)
	}
	h.advanceSince(t, "c1")

	h.backend.childrenErr = errors.New("boom")
	if _, err := h.svc.Children(context.Background(), "c1", path, false); err == nil {
		t.Fatal("Children: want an error from the failing backend, got nil")
	}
	h.backend.childrenErr = nil

	got, _, err := h.repos.Metadata.Get("c1", path, "children")
	if err != nil {
		t.Fatalf("Get: %v", err)
	}
	if got == nil {
		t.Error("stale payload was dropped after a failing re-fetch, want it to survive on disk")
	}
}

func TestRefreshingOneKindDoesNotFreshenAnother(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})

	if _, err := h.svc.Children(context.Background(), "c1", path, false); err != nil {
		t.Fatalf("seed children: %v", err)
	}
	if _, err := h.svc.SchemaColumns(context.Background(), "c1", path, false); err != nil {
		t.Fatalf("seed columns: %v", err)
	}
	h.advanceSince(t, "c1") // both kinds are now stale, sharing one row

	childrenBefore := requestCount(t, h, "adapter:children")
	columnsBefore := requestCount(t, h, "adapter:schemaColumns")

	result, err := h.svc.Children(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("Children: %v", err)
	}
	if result.Source != "server" {
		t.Fatalf("children Source = %q, want server", result.Source)
	}
	if got := requestCount(t, h, "adapter:children"); got != childrenBefore+1 {
		t.Fatalf("children backend calls = %d, want %d", got, childrenBefore+1)
	}

	// columns must STILL read as stale — a row-level fetched_at would have been stamped by the
	// children write above (same row) and wrongly made this look freshly fetched too.
	colResult, err := h.svc.SchemaColumns(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("SchemaColumns: %v", err)
	}
	if colResult.Source != "server" {
		t.Errorf("columns Source = %q, want server (a row-level fetchedAt would wrongly freshen this)", colResult.Source)
	}
	if got := requestCount(t, h, "adapter:schemaColumns"); got != columnsBefore+1 {
		t.Errorf("columns backend calls = %d, want %d", got, columnsBefore+1)
	}
}

func TestPreP24RowIsStaleWhenConnectedAndServedWhenNot(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})

	legacyChildren := `[{"kind":"table","name":"x","path":"table:x","hasChildren":false}]`
	if _, err := h.repos.Metadata.DB.Exec(
		`INSERT INTO connection_metadata_cache (connection_id, path, kind, payload_json, fetched_at, etag)
		 VALUES (?, ?, 'children', ?, ?, NULL)`,
		"c1", path, `{"children":`+legacyChildren+`}`, kiratime.NowMs(),
	); err != nil {
		t.Fatalf("seed legacy row: %v", err)
	}

	// Disconnected: served regardless of the missing fetchedAt (— no floor at all).
	h.fake.status["c1"] = "disconnected"
	before := requestCount(t, h, "adapter:children")
	result, err := h.svc.Children(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("Children while disconnected: %v", err)
	}
	if result.Source != "cache" {
		t.Errorf("Source = %q, want cache while disconnected", result.Source)
	}
	if got := requestCount(t, h, "adapter:children"); got != before {
		t.Errorf("backend was called while disconnected: %d new call(s)", got-before)
	}

	// Reconnected: the same still-legacy row (the disconnected read above wrote nothing) is stale
	// against any real epoch.
	h.fake.status["c1"] = "connected"
	h.fake.since["c1"] = time.Now().UnixMilli()
	result, err = h.svc.Children(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("Children while connected: %v", err)
	}
	if result.Source != "server" {
		t.Errorf("Source = %q, want server (a pre-P24 row must be stale once connected)", result.Source)
	}
	if got := requestCount(t, h, "adapter:children"); got != before+1 {
		t.Errorf("backend calls = %d, want %d", got, before+1)
	}
}

// TestInvalidateDropsEveryKindOnTheRow is F8's gap from the Go side: Invalidate on one path drops
// all four kinds sharing that row, not just whichever kind a caller happened to touch.
func TestInvalidateDropsEveryKindOnTheRow(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})

	if _, err := h.svc.Children(context.Background(), "c1", path, false); err != nil {
		t.Fatalf("seed children: %v", err)
	}
	if _, err := h.svc.Describe(context.Background(), "c1", path, false, nil); err != nil {
		t.Fatalf("seed describe: %v", err)
	}
	if _, err := h.svc.Definition(context.Background(), "c1", path, false, nil); err != nil {
		t.Fatalf("seed definition: %v", err)
	}
	if _, err := h.svc.SchemaColumns(context.Background(), "c1", path, false); err != nil {
		t.Fatalf("seed columns: %v", err)
	}

	if err := h.svc.Invalidate("c1", &path); err != nil {
		t.Fatalf("Invalidate: %v", err)
	}

	childrenResult, err := h.svc.Children(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("Children (post-invalidate): %v", err)
	}
	if childrenResult.Source != "server" {
		t.Errorf("children Source = %q, want server after Invalidate", childrenResult.Source)
	}
	describeResult, err := h.svc.Describe(context.Background(), "c1", path, false, nil)
	if err != nil {
		t.Fatalf("Describe (post-invalidate): %v", err)
	}
	if describeResult.Source != "server" {
		t.Errorf("describe Source = %q, want server after Invalidate", describeResult.Source)
	}
	definitionResult, err := h.svc.Definition(context.Background(), "c1", path, false, nil)
	if err != nil {
		t.Fatalf("Definition (post-invalidate): %v", err)
	}
	if definitionResult.Source != "server" {
		t.Errorf("definition Source = %q, want server after Invalidate", definitionResult.Source)
	}
	columnsResult, err := h.svc.SchemaColumns(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("SchemaColumns (post-invalidate): %v", err)
	}
	if columnsResult.Source != "server" {
		t.Errorf("columns Source = %q, want server after Invalidate", columnsResult.Source)
	}
}

// TestInvalidateConnectionDropsEveryPath is F9's gap: Invalidate with path == nil drops every row
// for that connection, and leaves every other connection's rows alone.
func TestInvalidateConnectionDropsEveryPath(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	h.seedConnection(t, "c2", "Conn Two")
	path1 := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})
	path2 := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "other"}})

	if _, err := h.svc.Children(context.Background(), "c1", path1, false); err != nil {
		t.Fatalf("seed c1/path1: %v", err)
	}
	if _, err := h.svc.Children(context.Background(), "c1", path2, false); err != nil {
		t.Fatalf("seed c1/path2: %v", err)
	}
	if _, err := h.svc.Children(context.Background(), "c2", path1, false); err != nil {
		t.Fatalf("seed c2/path1: %v", err)
	}

	if err := h.svc.Invalidate("c1", nil); err != nil {
		t.Fatalf("Invalidate: %v", err)
	}

	r1, err := h.svc.Children(context.Background(), "c1", path1, false)
	if err != nil {
		t.Fatalf("Children c1/path1 (post-invalidate): %v", err)
	}
	if r1.Source != "server" {
		t.Errorf("c1/path1 Source = %q, want server after connection-wide Invalidate", r1.Source)
	}
	r2, err := h.svc.Children(context.Background(), "c1", path2, false)
	if err != nil {
		t.Fatalf("Children c1/path2 (post-invalidate): %v", err)
	}
	if r2.Source != "server" {
		t.Errorf("c1/path2 Source = %q, want server after connection-wide Invalidate", r2.Source)
	}

	before := requestCount(t, h, "adapter:children")
	r3, err := h.svc.Children(context.Background(), "c2", path1, false)
	if err != nil {
		t.Fatalf("Children c2/path1 (should be untouched): %v", err)
	}
	if r3.Source != "cache" {
		t.Errorf("c2/path1 Source = %q, want cache — c1's Invalidate must not touch c2", r3.Source)
	}
	if got := requestCount(t, h, "adapter:children"); got != before {
		t.Errorf("c2's cache was invalidated by c1's connection-wide Invalidate")
	}
}

func TestFetchRacingAReconnectIsNotCachedAsFresh(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})

	// Simulates a reconnect landing while this fetch's own backend call is still in flight — the
	// epoch changes after Children captured it but before Children returns.
	h.backend.childrenMidFlight = func() { h.advanceSince(t, "c1") }
	result, err := h.svc.Children(context.Background(), "c1", path, false)
	if err != nil {
		t.Fatalf("Children (racing a reconnect): %v", err)
	}
	if result.Source != "server" {
		t.Fatalf("Source = %q, want server", result.Source)
	}
	h.backend.childrenMidFlight = nil

	if got, _, _ := h.repos.Metadata.Get("c1", path, "children"); got != nil {
		t.Errorf("a fetch racing a reconnect must not have cached its result, got a row: %s", got)
	}

	before := requestCount(t, h, "adapter:children")
	if _, err := h.svc.Children(context.Background(), "c1", path, false); err != nil {
		t.Fatalf("Children (post-race): %v", err)
	}
	if got := requestCount(t, h, "adapter:children"); got != before+1 {
		t.Errorf("backend calls after the race = %d, want %d (the raced fetch's result must not have been served as a cache hit)", got, before+1)
	}
}

func TestExplicitRefreshBeatsAFreshPayload(t *testing.T) {
	h := newHarness(t)
	h.seedConnection(t, "c1", "Conn One")
	path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: "app"}})

	if _, err := h.svc.Children(context.Background(), "c1", path, false); err != nil {
		t.Fatalf("seed payload: %v", err)
	}
	before := requestCount(t, h, "adapter:children")

	result, err := h.svc.Children(context.Background(), "c1", path, true)
	if err != nil {
		t.Fatalf("Children (refresh): %v", err)
	}
	if result.Source != "server" {
		t.Errorf("Source = %q, want server (refresh must bypass the cache even for a fresh payload)", result.Source)
	}
	if got := requestCount(t, h, "adapter:children"); got != before+1 {
		t.Errorf("backend calls = %d, want %d", got, before+1)
	}
}
