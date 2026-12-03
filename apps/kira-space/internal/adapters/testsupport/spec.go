package testsupport

import (
	"context"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Seg builds one model.PathSegment, shared by the acceptance specs.
func Seg(kind, name string) model.PathSegment { return model.PathSegment{Kind: kind, Name: name} }

// NodePath builds a model.NodePath for connectionID.
func NodePath(connectionID string, segments ...model.PathSegment) model.NodePath {
	return model.NodePath{ConnectionID: connectionID, Segments: segments}
}

// hasConnectionID is every per-adapter fixture's shape: a Config field whose ID names the
// connection.
type hasConnectionID interface {
	ConnectionID() string
}

// FixtureNodePath is NodePath for a fixture; each caller instantiates it as
// `var nodePath = testsupport.FixtureNodePath[*testsupport.XFixture]`.
func FixtureNodePath[F hasConnectionID](fixture F, segments ...model.PathSegment) model.NodePath {
	return NodePath(fixture.ConnectionID(), segments...)
}

// OffsetRead builds an offset-mode adapters.ReadRequest for path.
func OffsetRead(path model.NodePath, pageSize int) adapters.ReadRequest {
	return adapters.ReadRequest{Path: path, PageSize: pageSize, Cursor: model.PageCursor{Mode: "offset", Offset: 0}}
}

// InsertDeleteRoundTrip inserts two rows, deletes one by key, and reads the survivor; path's table
// must exist, empty.
func InsertDeleteRoundTrip(t *testing.T, a adapters.Adapter, path model.NodePath) {
	t.Helper()
	ctx := context.Background()

	insertPlan := model.MutationPlan{
		Path: path,
		Ops: []model.MutationRowOp{
			{Kind: "insert", Values: model.RowValues{{Name: "id", Value: Strp("1")}, {Name: "name", Value: Strp("first")}}},
			{Kind: "insert", Values: model.RowValues{{Name: "id", Value: Strp("2")}, {Name: "name", Value: Strp("second")}}},
		},
	}
	if _, err := a.Mutate(ctx, insertPlan, adapters.NewOpCtx("op-insdel-1")); err != nil {
		t.Fatalf("Mutate(insert): %v", err)
	}
	countAfterInsert, err := a.Count(ctx, adapters.CountRequest{Path: path}, adapters.NewOpCtx("op-insdel-2"))
	if err != nil {
		t.Fatalf("Count: %v", err)
	}
	if countAfterInsert.Value != 2 {
		t.Fatalf("Count after insert = %d, want 2", countAfterInsert.Value)
	}

	deletePlan := model.MutationPlan{
		Path: path,
		Ops:  []model.MutationRowOp{{Kind: "delete", Key: model.RowValues{{Name: "id", Value: Strp("1")}}}},
	}
	result, err := a.Mutate(ctx, deletePlan, adapters.NewOpCtx("op-insdel-3"))
	if err != nil {
		t.Fatalf("Mutate(delete): %v", err)
	}
	if result.AffectedRows != 1 {
		t.Errorf("AffectedRows = %d, want 1", result.AffectedRows)
	}
	countAfterDelete, err := a.Count(ctx, adapters.CountRequest{Path: path}, adapters.NewOpCtx("op-insdel-4"))
	if err != nil {
		t.Fatalf("Count: %v", err)
	}
	if countAfterDelete.Value != 1 {
		t.Fatalf("Count after delete = %d, want 1", countAfterDelete.Value)
	}

	read, err := a.Read(ctx, adapters.ReadRequest{
		Path: path, PageSize: 10, Cursor: model.PageCursor{Mode: "offset", Offset: 0},
	}, adapters.NewOpCtx("op-insdel-5"))
	if err != nil {
		t.Fatalf("Read: %v", err)
	}
	readPage := read.(page.TabularPage)
	id := CellAt(t, readPage, 0, 0)
	if id == nil || *id != "2" {
		t.Errorf("surviving row id = %v, want 2", id)
	}
}

// ChildNames extracts every node's Name from a Children() result, in order.
func ChildNames(t *testing.T, children adapters.TreeChildren) []string {
	t.Helper()
	names := make([]string, len(children.Nodes))
	for i, n := range children.Nodes {
		names[i] = n.Name
	}
	return names
}

// ContainsName reports whether want is present in names.
func ContainsName(names []string, want string) bool {
	for _, n := range names {
		if n == want {
			return true
		}
	}
	return false
}

// CellAt reads one cell of a TabularPage as *string (nil for SQL NULL).
func CellAt(t *testing.T, p page.TabularPage, col, row int) *string {
	t.Helper()
	chunk := p.Chunks[col]
	if page.IsNull(chunk, row) {
		return nil
	}
	text := page.CellText(chunk, row)
	return &text
}

// chunkCellAt is CellAt for one page.Chunk, keeping null distinct from empty string.
func chunkCellAt(t *testing.T, chunk page.Chunk, row int) *string {
	t.Helper()
	if page.IsNull(chunk, row) {
		return nil
	}
	text := page.CellText(chunk, row)
	return &text
}

// DocIDAt reads row's pre-serialized EJSON _id text from a DocumentPage.
func DocIDAt(t *testing.T, p page.DocumentPage, row int) *string {
	t.Helper()
	return chunkCellAt(t, p.IDs, row)
}

// DocBodyAt reads row's pre-serialized EJSON document body text from a DocumentPage.
func DocBodyAt(t *testing.T, p page.DocumentPage, row int) *string {
	t.Helper()
	return chunkCellAt(t, p.Bodies, row)
}

// KVPairs reads KeyValuePage pairs into a map, since callers assert the exact set and HSCAN order
// is unstable.
func KVPairs(t *testing.T, p page.KeyValuePage) map[string]string {
	t.Helper()
	out := make(map[string]string, p.RowCount)
	for row := 0; row < p.RowCount; row++ {
		field := chunkCellAt(t, p.Fields, row)
		value := chunkCellAt(t, p.Values, row)
		if field == nil {
			t.Fatalf("KVPairs: field at row %d is null, want a real field name", row)
		}
		if value == nil {
			out[*field] = ""
			continue
		}
		out[*field] = *value
	}
	return out
}

// KVValueAt reads row's value text from a KeyValuePage, keeping the row order KVPairs' map loses.
func KVValueAt(t *testing.T, p page.KeyValuePage, row int) *string {
	t.Helper()
	return chunkCellAt(t, p.Values, row)
}

// KVFieldAt is KVValueAt for the field column, such as a redis set's synthetic index.
func KVFieldAt(t *testing.T, p page.KeyValuePage, row int) *string {
	t.Helper()
	return chunkCellAt(t, p.Fields, row)
}

// Strp returns a pointer to s.
func Strp(s string) *string { return &s }

// StreamKeyAt reads a row's key text from a StreamPage, nil-able like DocIDAt.
func StreamKeyAt(t *testing.T, p page.StreamPage, row int) *string {
	t.Helper()
	return chunkCellAt(t, p.Keys, row)
}

// StreamHeadersAt reads row's headers cell text from a StreamPage, as asserted literal JSON.
func StreamHeadersAt(t *testing.T, p page.StreamPage, row int) *string {
	t.Helper()
	return chunkCellAt(t, p.Headers, row)
}

// StreamAttrsAt reads row's pre-serialized system-attributes cell text from a StreamPage.
func StreamAttrsAt(t *testing.T, p page.StreamPage, row int) *string {
	t.Helper()
	return chunkCellAt(t, p.Attrs, row)
}

// StreamTimestampAt reads row's ISO-8601 timestamp cell text from a StreamPage.
func StreamTimestampAt(t *testing.T, p page.StreamPage, row int) *string {
	t.Helper()
	return chunkCellAt(t, p.Timestamps, row)
}

// StreamBodyAt reads row's body cell text from a StreamPage.
func StreamBodyAt(t *testing.T, p page.StreamPage, row int) *string {
	t.Helper()
	return chunkCellAt(t, p.Bodies, row)
}

// KeysetForwardIDs follows NextToken from page one, returns column 0's text, and fails on a runaway
// loop.
func KeysetForwardIDs(t *testing.T, a adapters.Adapter, path model.NodePath, sort *model.SortSpec, pageSize, wantRows int) []string {
	t.Helper()
	cursor := model.PageCursor{Mode: "offset", Offset: 0}
	var ids []string
	for pages := 0; ; pages++ {
		if pages > wantRows {
			t.Fatalf("keyset paging did not terminate after %d pages (ids so far %v)", pages, ids)
		}
		p, err := a.Read(context.Background(), adapters.ReadRequest{Path: path, Sort: sort, PageSize: pageSize, Cursor: cursor}, adapters.NewOpCtx("op-keyset-forward"))
		if err != nil {
			t.Fatalf("Read(%v): %v", cursor, err)
		}
		tp := p.(page.TabularPage)
		for row := 0; row < tp.RowCount; row++ {
			ids = append(ids, *CellAt(t, tp, 0, row))
		}
		if !tp.Position.HasMore {
			return ids
		}
		if tp.Position.NextToken == nil {
			t.Fatal("HasMore without a NextToken: table is not keyset-eligible")
		}
		cursor = model.PageCursor{Mode: "after", Token: *tp.Position.NextToken}
	}
}
