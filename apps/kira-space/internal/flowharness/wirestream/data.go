package wirestream

import (
	"encoding/json"
	"fmt"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	flatbuffers "github.com/google/flatbuffers/go"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/adapters"
	wireipc "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/ipcerr"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page/wire"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/sidecar"
)

// DataStream is a client of the engine data plane over an in-memory connection, the only way to
// drive grid read, count, preview and mutate.
type DataStream struct {
	t    testing.TB
	conn sidecar.Stream
	wg   sync.WaitGroup

	closeOnce sync.Once
	mu        sync.Mutex
	waiters   map[int]chan []byte
	nextID    int
	// lost is why the connection ended; the waiters of that time are closed.
	lost error
}

type DataPage struct {
	Kind      string
	Columns   []DataColumn
	RowCount  int
	Rows      [][]any
	Truncated []bool
	Binary    [][]bool
	HasMore   bool
	NextToken string
	PrevToken string
	Strategy  string
	// PosTruncated is PagePosition.truncated (a capped read).
	PosTruncated bool
}

// DataColumn is one tabular column descriptor.
type DataColumn struct {
	Name, DataType, TypeClass string
	Nullable, PK, Generated   bool
}

type DataError struct {
	Code, Message string
	Details       string `json:",omitempty"`
}

func (e *DataError) Error() string { return e.Code + ": " + e.Message }

var dataStreamSeq atomic.Int64

// OpenData is a client of the engine stream over conn.
func OpenData(t testing.TB, conn sidecar.Stream) *DataStream {
	t.Helper()
	s := &DataStream{t: t, conn: conn, waiters: map[int]chan []byte{}, nextID: int(dataStreamSeq.Add(1)) * 1000}
	s.wg.Add(1)
	go func() {
		defer s.wg.Done()
		for {
			raw, err := conn.Receive()
			if err != nil {
				s.drop(err)
				return
			}
			if !wire.FrameBufferHasIdentifier(raw) {
				continue
			}
			f := wire.GetRootAsFrame(raw, 0)
			if f.Kind() != wire.FrameKindres {
				continue
			}
			s.mu.Lock()
			w := s.waiters[int(f.Id())]
			delete(s.waiters, int(f.Id()))
			s.mu.Unlock()
			if w != nil {
				w <- raw
			}
		}
	}()
	t.Cleanup(s.Close)
	return s
}

// drop fails every request still waiting, and every later one.
func (s *DataStream) drop(cause error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	s.lost = fmt.Errorf("data stream: connection ended: %w", cause)
	for _, reply := range s.waiters {
		close(reply)
	}
	clear(s.waiters)
}

// answer is the response of request id out of what its reply channel gave.
func (s *DataStream) answer(id int, raw []byte, ok bool) (*wire.Frame, error) {
	if !ok {
		s.mu.Lock()
		defer s.mu.Unlock()
		return nil, s.lost
	}
	return decodeResponse(id, raw)
}

func (s *DataStream) await(id int, reply chan []byte) (*wire.Frame, error) {
	raw, ok := <-reply
	return s.answer(id, raw, ok)
}

func (s *DataStream) Close() {
	s.closeOnce.Do(func() { closeStream(s.conn) })
	done := make(chan struct{})
	go func() { s.wg.Wait(); close(done) }()
	select {
	case <-done:
	case <-time.After(10 * time.Second):
		s.t.Error("data stream did not shut down within 10s")
	}
}

func (s *DataStream) send(op string, payload any) (*wire.Frame, error) {
	s.t.Helper()
	reply, id := s.fire(op, payload)
	select {
	case raw, ok := <-reply:
		return s.answer(id, raw, ok)
	case <-time.After(60 * time.Second):
		s.t.Fatalf("data stream %s: no response in 60s", op)
		return nil, nil
	}
}

func (s *DataStream) fire(op string, payload any) (chan []byte, int) {
	s.t.Helper()
	body, err := json.Marshal(payload)
	if err != nil {
		s.t.Fatalf("data stream %s: marshal: %v", op, err)
	}
	s.mu.Lock()
	s.nextID++
	id := s.nextID
	reply := make(chan []byte, 1)
	if s.lost != nil {
		close(reply)
	} else {
		s.waiters[id] = reply
	}
	s.mu.Unlock()
	frame, _ := json.Marshal(map[string]any{"kind": "req", "id": id, "op": op, "payload": json.RawMessage(body)})
	if err := s.conn.Send(frame); err != nil {
		s.t.Fatalf("data stream %s: send: %v", op, err)
	}
	return reply, id
}

func decodeResponse(id int, raw []byte) (*wire.Frame, error) {
	f := wire.GetRootAsFrame(raw, 0)
	if !f.Ok() {
		e := f.Error(nil)
		if e == nil {
			return nil, &DataError{Code: string(wireipc.CodeInternal), Message: fmt.Sprintf("request %d failed without detail", id)}
		}
		return nil, &DataError{Code: string(e.Code()), Message: string(e.Message()), Details: string(e.Details())}
	}
	return f, nil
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

func (r ReadArgs) wire() adapterhost.ReadRequestWire {
	if r.OpID == "" {
		r.OpID = ids.NewID()
	}
	if r.PageSize == 0 {
		r.PageSize = 100
	}
	if r.Cursor.Mode == "" {
		r.Cursor = model.PageCursor{Mode: "offset"}
	}
	return adapterhost.ReadRequestWire{OpID: r.OpID, ConnectionID: r.ConnectionID, Path: r.Path, Projection: r.Projection,
		Filter: r.Filter, Sort: r.Sort, PageSize: r.PageSize, Cursor: r.Cursor}
}

// Read sends data:read and decodes the page.
func (s *DataStream) Read(args ReadArgs) (DataPage, string, error) {
	s.t.Helper()
	f, err := s.send("data:read", args.wire())
	if err != nil {
		return DataPage{}, "", err
	}
	var rr wire.ReadResponse
	rr.Init(payloadTab(s.t, f).Bytes, payloadTab(s.t, f).Pos)
	var p wire.Page
	if rr.Page(&p) == nil {
		s.t.Fatal("read response has no page")
	}
	return decodePage(s.t, &p), sourceName(rr.Source()), nil
}

func (s *DataStream) ReadFire(args ReadArgs) (opID string, wait func() (DataPage, error)) {
	s.t.Helper()
	w := args.wire()
	reply, id := s.fire("data:read", w)
	return w.OpID, func() (DataPage, error) {
		f, err := s.await(id, reply)
		if err != nil {
			return DataPage{}, err
		}
		var rr wire.ReadResponse
		rr.Init(payloadTab(s.t, f).Bytes, payloadTab(s.t, f).Pos)
		var p wire.Page
		rr.Page(&p)
		return decodePage(s.t, &p), nil
	}
}

// Count sends data:count.
func (s *DataStream) Count(connID, path string, filter *string, refresh bool) (value int64, exact bool, err error) {
	s.t.Helper()
	f, err := s.send("data:count", adapterhost.CountRequestWire{OpID: ids.NewID(), ConnectionID: connID, Path: path, Filter: filter, Refresh: refresh})
	if err != nil {
		return 0, false, err
	}
	var cr wire.CountResponse
	tab := payloadTab(s.t, f)
	cr.Init(tab.Bytes, tab.Pos)
	return int64(cr.Value()), cr.Exact(), nil
}

func (s *DataStream) Preview(connID, path string, ops []model.MutationRowOp) ([]string, error) {
	s.t.Helper()
	f, err := s.send("data:preview", adapterhost.PreviewRequestWire{ConnectionID: connID, Path: path, Ops: ops})
	if err != nil {
		return nil, err
	}
	var pr wire.PreviewResponse
	tab := payloadTab(s.t, f)
	pr.Init(tab.Bytes, tab.Pos)
	out := make([]string, pr.StatementsLength())
	for i := range out {
		out[i] = string(pr.Statements(i))
	}
	return out, nil
}

// Mutate sends data:mutate.
func (s *DataStream) Mutate(connID, path string, ops []model.MutationRowOp) (int, error) {
	s.t.Helper()
	return s.MutateOp(ids.NewID(), connID, path, ops)
}

func (s *DataStream) MutateOp(opID, connID, path string, ops []model.MutationRowOp) (int, error) {
	s.t.Helper()
	f, err := s.send("data:mutate", adapterhost.MutateRequestWire{OpID: opID, ConnectionID: connID, Path: path, Ops: ops})
	if err != nil {
		return 0, err
	}
	var mr wire.MutateResponse
	tab := payloadTab(s.t, f)
	mr.Init(tab.Bytes, tab.Pos)
	return int(mr.AffectedRows()), nil
}

// CacheBudget sends cache:stats and returns the page cache's byte budget.
func (s *DataStream) CacheBudget() int {
	s.t.Helper()
	f, err := s.send("cache:stats", struct{}{})
	if err != nil {
		s.t.Fatalf("cache:stats: %v", err)
	}
	var stats wire.CacheStats
	tab := payloadTab(s.t, f)
	stats.Init(tab.Bytes, tab.Pos)
	return int(stats.L2BudgetBytes())
}

func (s *DataStream) Invalidate(connID, path, scope string) error {
	s.t.Helper()
	_, err := s.send("data:invalidate", adapterhost.InvalidateRequestWire{ConnectionID: connID, Path: path, Scope: scope})
	return err
}

// Execute sends data:execute.
func (s *DataStream) Execute(connID, path string, stmts ...string) ([]DataPage, error) {
	s.t.Helper()
	pages, _, err := s.ExecuteTx(connID, path, stmts...)
	return pages, err
}

func (s *DataStream) ExecuteTx(connID, path string, stmts ...string) ([]DataPage, adapters.TxState, error) {
	s.t.Helper()
	return s.ExecuteOp(ids.NewID(), connID, path, stmts...)
}

// ExecuteOp is ExecuteTx under the caller's operation id, a malformed one included.
func (s *DataStream) ExecuteOp(opID, connID, path string, stmts ...string) ([]DataPage, adapters.TxState, error) {
	s.t.Helper()
	f, err := s.send("data:execute", adapterhost.ExecuteRequestWire{OpID: opID, ConnectionID: connID, Path: path, Statements: stmts})
	if err != nil {
		return nil, adapters.TxUnknown, err
	}
	var er wire.ExecuteResponse
	tab := payloadTab(s.t, f)
	er.Init(tab.Bytes, tab.Pos)
	out := make([]DataPage, er.PagesLength())
	for i := range out {
		var p wire.Page
		er.Pages(&p, i)
		out[i] = decodePage(s.t, &p)
	}
	return out, adapters.TxState(er.Transaction()), nil
}

func (s *DataStream) ExecuteFire(connID, path string, stmts ...string) (opID string, wait func() ([]DataPage, error)) {
	s.t.Helper()
	w := adapterhost.ExecuteRequestWire{OpID: ids.NewID(), ConnectionID: connID, Path: path, Statements: stmts}
	reply, id := s.fire("data:execute", w)
	return w.OpID, func() ([]DataPage, error) {
		f, err := s.await(id, reply)
		if err != nil {
			return nil, err
		}
		var er wire.ExecuteResponse
		tab := payloadTab(s.t, f)
		er.Init(tab.Bytes, tab.Pos)
		out := make([]DataPage, er.PagesLength())
		for i := range out {
			var p wire.Page
			er.Pages(&p, i)
			out[i] = decodePage(s.t, &p)
		}
		return out, nil
	}
}

func payloadTab(t testing.TB, f *wire.Frame) flatbuffers.Table {
	t.Helper()
	var tab flatbuffers.Table
	if !f.Payload(&tab) {
		t.Fatal("response frame has no payload")
	}
	return tab
}

func sourceName(s wire.Source) string { return wire.EnumNamesSource[s] }

func decodeChunk(c *wire.Chunk) (cells []any, trunc, binary []bool) {
	if c == nil {
		return nil, nil, nil
	}
	data, nulls := c.DataBytes(), c.NullsBytes()
	// Truncated and binary list the rows they hold for.
	truncated, base64 := map[uint32]bool{}, map[uint32]bool{}
	for i := 0; i < c.TruncatedLength(); i++ {
		truncated[c.Truncated(i)] = true
	}
	for i := 0; i < c.BinaryLength(); i++ {
		base64[c.Binary(i)] = true
	}
	for i := 0; i+1 < c.OffsetsLength(); i++ {
		if nulls[i>>3]&(1<<(i&7)) != 0 {
			cells = append(cells, nil)
		} else {
			cells = append(cells, string(data[c.Offsets(i):c.Offsets(i+1)]))
		}
		trunc = append(trunc, truncated[uint32(i)])
		binary = append(binary, base64[uint32(i)])
	}
	return cells, trunc, binary
}

func decodePosition(dp *DataPage, pos *wire.PagePosition) {
	if pos == nil {
		return
	}
	dp.HasMore = pos.HasMore()
	dp.NextToken = string(pos.NextToken())
	dp.PrevToken = string(pos.PrevToken())
	dp.Strategy = wire.EnumNamesStrategy[pos.Strategy()]
	dp.PosTruncated = pos.Truncated()
}

func decodePage(t testing.TB, p *wire.Page) DataPage {
	t.Helper()
	var body flatbuffers.Table
	if !p.Body(&body) {
		t.Fatal("page has no body")
	}
	var dp DataPage
	switch p.BodyType() {
	case wire.PageBodyTabularPage:
		var tp wire.TabularPage
		tp.Init(body.Bytes, body.Pos)
		dp.Kind, dp.RowCount = "tabular", int(tp.RowCount())
		for i := 0; i < tp.ColumnsLength(); i++ {
			var cd wire.ColumnDescriptor
			tp.Columns(&cd, i)
			dp.Columns = append(dp.Columns, DataColumn{Name: string(cd.Name()), DataType: string(cd.DataType()), TypeClass: wire.EnumNamesTypeClass[cd.TypeClass()],
				Nullable: cd.Nullable(), PK: cd.IsPrimaryKey(), Generated: cd.Generated()})
		}
		dp.Rows = make([][]any, dp.RowCount)
		dp.Truncated = make([]bool, dp.RowCount)
		dp.Binary = make([][]bool, dp.RowCount)
		for r := range dp.Rows {
			dp.Rows[r] = make([]any, len(dp.Columns))
			dp.Binary[r] = make([]bool, len(dp.Columns))
		}
		for ci := 0; ci < tp.ChunksLength(); ci++ {
			var c wire.Chunk
			tp.Chunks(&c, ci)
			cells, tr, bin := decodeChunk(&c)
			for r := range cells {
				if r < dp.RowCount {
					dp.Rows[r][ci] = cells[r]
					dp.Truncated[r] = dp.Truncated[r] || tr[r]
					dp.Binary[r][ci] = bin[r]
				}
			}
		}
		decodePosition(&dp, tp.Position(nil))
	case wire.PageBodyDocumentPage:
		var d wire.DocumentPage
		d.Init(body.Bytes, body.Pos)
		dp.Kind, dp.RowCount = "document", int(d.RowCount())
		dp.Rows = zipChunks(d.Ids(nil), d.Bodies(nil))
		_, dp.Truncated, _ = decodeChunk(d.Bodies(nil))
		decodePosition(&dp, d.Position(nil))
	case wire.PageBodyKeyValuePage:
		var k wire.KeyValuePage
		k.Init(body.Bytes, body.Pos)
		dp.Kind, dp.RowCount = "keyvalue", int(k.RowCount())
		dp.Rows = zipChunks(k.Fields(nil), k.Values(nil))
		_, _, vbin := decodeChunk(k.Values(nil))
		dp.Binary = make([][]bool, len(vbin))
		for i, b := range vbin {
			dp.Binary[i] = []bool{false, b}
		}
		decodePosition(&dp, k.Position(nil))
	case wire.PageBodyStreamPage:
		var sp wire.StreamPage
		sp.Init(body.Bytes, body.Pos)
		dp.Kind, dp.RowCount = "stream", int(sp.RowCount())
		dp.Rows = zipChunks(sp.Keys(nil), sp.Headers(nil), sp.Attrs(nil), sp.Timestamps(nil), sp.Bodies(nil))
		decodePosition(&dp, sp.Position(nil))
	default:
		t.Fatalf("unknown page body type %v", p.BodyType())
	}
	return dp
}

func zipChunks(chunks ...*wire.Chunk) [][]any {
	cols := make([][]any, len(chunks))
	rows := 0
	for i, c := range chunks {
		cols[i], _, _ = decodeChunk(c)
		rows = max(rows, len(cols[i]))
	}
	out := make([][]any, rows)
	for r := range out {
		out[r] = make([]any, len(cols))
		for c := range cols {
			if r < len(cols[c]) {
				out[r][c] = cols[c][r]
			}
		}
	}
	return out
}

func (s *DataStream) DownloadFire(connID, path, dest string) (opID string, wait func() (int64, error)) {
	s.t.Helper()
	opID = ids.NewID()
	reply, id := s.fire("data:objectDownload", adapterhost.ObjectDownloadRequestWire{OpID: opID, ConnectionID: connID, Path: path, DestPath: dest})
	return opID, func() (int64, error) {
		f, err := s.await(id, reply)
		if err != nil {
			return 0, err
		}
		var dr wire.ObjectDownloadResponse
		tab := payloadTab(s.t, f)
		dr.Init(tab.Bytes, tab.Pos)
		return int64(dr.Bytes()), nil
	}
}

// Download sends data:objectDownload and waits.
func (s *DataStream) Download(connID, path, dest string) (int64, error) {
	s.t.Helper()
	_, wait := s.DownloadFire(connID, path, dest)
	return wait()
}
