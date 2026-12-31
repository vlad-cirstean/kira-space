package flowharness

import (
	"encoding/json"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wirestream"
	wiremodel "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/sidecar"
)

type (
	DataPage   = wirestream.DataPage
	DataColumn = wirestream.DataColumn
	DataError  = wirestream.DataError
)

// DataStream is wirestream's engine stream taking the core's own types, which have the same JSON
// as the copies it sends.
type DataStream struct {
	*wirestream.DataStream
	t testing.TB
}

func (a *App) DataStream(t testing.TB) *DataStream {
	t.Helper()
	conn := servePipe(func(s sidecar.Stream) { bridge.ServeEngineStream(a.W.Router, s, true) })
	return &DataStream{DataStream: wirestream.OpenData(t, conn), t: t}
}

// ReadArgs is one data:read request; zero PageSize means 100, zero Cursor offset 0.
type ReadArgs struct {
	OpID         string
	ConnectionID string
	Path         string
	Projection   []string
	Filter       *string
	Sort         *model.SortSpec
	PageSize     int
	Cursor       model.PageCursor
}

// asWire is v as its copy: the two have one JSON.
func asWire[T any](t testing.TB, v any) T {
	t.Helper()
	var out T
	raw, err := json.Marshal(v)
	if err == nil {
		err = json.Unmarshal(raw, &out)
	}
	if err != nil {
		t.Fatalf("data stream: %v", err)
	}
	return out
}

func (s *DataStream) wireRead(args ReadArgs) wirestream.ReadArgs {
	s.t.Helper()
	out := wirestream.ReadArgs{OpID: args.OpID, ConnectionID: args.ConnectionID, Path: args.Path,
		Projection: args.Projection, Filter: args.Filter, PageSize: args.PageSize}
	if args.Sort != nil {
		sort := asWire[wiremodel.SortSpec](s.t, args.Sort)
		out.Sort = &sort
	}
	// A zero cursor has no JSON: the stream fills in the default.
	if args.Cursor.Mode != "" {
		out.Cursor = asWire[wiremodel.PageCursor](s.t, args.Cursor)
	}
	return out
}

func (s *DataStream) wireOps(ops []model.MutationRowOp) []wiremodel.MutationRowOp {
	s.t.Helper()
	return asWire[[]wiremodel.MutationRowOp](s.t, ops)
}

// Read sends data:read and decodes the page.
func (s *DataStream) Read(args ReadArgs) (DataPage, string, error) {
	s.t.Helper()
	return s.DataStream.Read(s.wireRead(args))
}

func (s *DataStream) ReadFire(args ReadArgs) (opID string, wait func() (DataPage, error)) {
	s.t.Helper()
	return s.DataStream.ReadFire(s.wireRead(args))
}

func (s *DataStream) Preview(connID, path string, ops []model.MutationRowOp) ([]string, error) {
	s.t.Helper()
	return s.DataStream.Preview(connID, path, s.wireOps(ops))
}

func MutateWire(connID, path string, ops []model.MutationRowOp) adapterhost.MutateRequestWire {
	return adapterhost.MutateRequestWire{OpID: "<op>", ConnectionID: connID, Path: path, Ops: ops}
}

// Mutate sends data:mutate.
func (s *DataStream) Mutate(connID, path string, ops []model.MutationRowOp) (int, error) {
	s.t.Helper()
	return s.DataStream.Mutate(connID, path, s.wireOps(ops))
}

func (s *DataStream) MutateOp(opID, connID, path string, ops []model.MutationRowOp) (int, error) {
	s.t.Helper()
	return s.DataStream.MutateOp(opID, connID, path, s.wireOps(ops))
}

func (s *DataStream) ExecuteTx(connID, path string, stmts ...string) ([]DataPage, adapters.TxState, error) {
	s.t.Helper()
	pages, tx, err := s.DataStream.ExecuteTx(connID, path, stmts...)
	return pages, adapters.TxState(tx), err
}
