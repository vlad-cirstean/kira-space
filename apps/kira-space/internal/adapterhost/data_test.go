package adapterhost

import (
	"context"
	"encoding/json"
	"sync/atomic"
	"testing"

	"github.com/google/uuid"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/enginecache"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// dataFakeAdapter makes every dispatcher-reachable method overridable; readCalls is atomic for
// concurrent Read.
type dataFakeAdapter struct {
	adapters.Adapter
	readCalls atomic.Int64
	readFn    func() (page.Page, error)
	// readCtxFn replaces readFn so a test can observe Read's ctx (cancellation propagation).
	readCtxFn func(ctx context.Context) (page.Page, error)
	mutateFn  func() (model.MutationResult, error)
	previewFn func() ([]string, error)
}

func (a *dataFakeAdapter) Read(ctx context.Context, req adapters.ReadRequest, op *adapters.OpCtx) (page.Page, error) {
	a.readCalls.Add(1)
	if a.readCtxFn != nil {
		return a.readCtxFn(ctx)
	}
	return a.readFn()
}
func (a *dataFakeAdapter) Mutate(ctx context.Context, plan model.MutationPlan, op *adapters.OpCtx) (model.MutationResult, error) {
	return a.mutateFn()
}
func (a *dataFakeAdapter) Preview(plan model.MutationPlan) ([]string, error) {
	return a.previewFn()
}
func newDispatcher() (*Dispatcher, *Host) {
	cache := enginecache.NewCache(enginecache.DefaultPageBudgetBytes, nil)
	host := NewHost(adapters.Deps{}, cache)
	return NewDispatcher(host, cache), host
}

const testConnID = "conn-read"

func readReq(pageSize int) ReadRequestWire {
	return ReadRequestWire{
		OpID: "ff6ba664-c8f9-7f08-844d-90db1fa6759e", ConnectionID: testConnID, Path: "database:app/table:t",
		PageSize: pageSize, Cursor: model.PageCursor{Mode: "offset", Offset: 0},
	}
}

// A miss runs and caches; a repeat hit touches no server and emits no op:start/op:end.
func TestDispatcher_Read_CacheAsideDiscipline(t *testing.T) {
	d, host := newDispatcher()
	fake := &dataFakeAdapter{readFn: func() (page.Page, error) {
		return page.TabularPage{RowCount: 3, ByteSize: 30}, nil
	}}
	adapters.SetLiveAdapter(testConnID, fake)
	defer adapters.DeleteLiveAdapter(testConnID)

	events, unsubscribe := host.Subscribe()
	defer unsubscribe()

	resp1, err := d.Read(context.Background(), readReq(10))
	if err != nil {
		t.Fatalf("first Read: %v", err)
	}
	if resp1.Source != "server" {
		t.Errorf("first Read source = %q, want server", resp1.Source)
	}
	if fake.readCalls.Load() != 1 {
		t.Fatalf("adapter.Read calls = %d, want 1", fake.readCalls.Load())
	}
	<-events // op:start
	<-events // op:end

	resp2, err := d.Read(context.Background(), readReq(10))
	if err != nil {
		t.Fatalf("second Read: %v", err)
	}
	if resp2.Source != "cache" {
		t.Errorf("second Read source = %q, want cache", resp2.Source)
	}
	if fake.readCalls.Load() != 1 {
		t.Errorf("adapter.Read calls after cache hit = %d, want still 1", fake.readCalls.Load())
	}
	select {
	case e := <-events:
		t.Fatalf("a cache hit must not emit an op event, got %+v", e)
	default:
	}
}

// Invalidation must run even when Mutate fails: a partially applied plan changed the server.
func TestDispatcher_Mutate_InvalidatesEvenOnFailure(t *testing.T) {
	d, _ := newDispatcher()
	fake := &dataFakeAdapter{mutateFn: func() (model.MutationResult, error) {
		return model.MutationResult{}, adapters.New(adapters.CodeQuery, "boom", nil)
	}}
	adapters.SetLiveAdapter(testConnID, fake)
	defer adapters.DeleteLiveAdapter(testConnID)

	// Seed a page and count in the dispatcher's Cache to see whether Mutate's defer ran.
	req := readReq(10)
	key, label := enginecache.PageCacheKey(enginecache.ReadRequest{
		ConnectionID: req.ConnectionID, Path: req.Path, PageSize: req.PageSize, Cursor: req.Cursor,
	})
	d.cache.StorePage(key, label, enginecache.ReadRequest{ConnectionID: req.ConnectionID, Path: req.Path, PageSize: req.PageSize, Cursor: req.Cursor}, page.TabularPage{ByteSize: 10})

	_, err := d.Mutate(context.Background(), MutateRequestWire{
		OpID: "2cd6ccfb-07e4-75b8-88ad-2b0969075511", ConnectionID: testConnID, Path: req.Path,
		Ops: []model.MutationRowOp{{Kind: "delete", Key: model.RowValues{{Name: "id", Value: strp("1")}}}},
	})
	if err == nil {
		t.Fatal("expected the mutate failure to propagate")
	}
	if _, ok := d.cache.ReadPage(key); ok {
		t.Error("a failed mutate must still drop the target's cached pages")
	}
}

// A Read whose cache miss is in flight during a mutation's invalidation must not cache its stale
// result.
func TestDispatcher_Read_DoesNotCacheStaleResultRacingConcurrentInvalidate(t *testing.T) {
	d, _ := newDispatcher()
	const connID, path = "conn-race", "database:app/table:t"

	readStarted := make(chan struct{})
	proceed := make(chan struct{})
	fake := &dataFakeAdapter{readCtxFn: func(ctx context.Context) (page.Page, error) {
		close(readStarted)
		<-proceed // held open until the test invalidates this target
		return page.TabularPage{RowCount: 1, ByteSize: 10}, nil
	}}
	adapters.SetLiveAdapter(connID, fake)
	defer adapters.DeleteLiveAdapter(connID)

	req := ReadRequestWire{
		OpID: "97344332-9e99-7dad-8342-8cf8696c9c6e", ConnectionID: connID, Path: path, PageSize: 10,
		Cursor: model.PageCursor{Mode: "offset", Offset: 0},
	}

	readDone := make(chan struct{})
	go func() {
		defer close(readDone)
		if _, err := d.Read(context.Background(), req); err != nil {
			t.Errorf("Read: %v", err)
		}
	}()
	<-readStarted

	// A concurrent mutation on the same target lands mid-read: the guarded race.
	d.cache.InvalidateAfterMutation(connID, path)
	close(proceed)
	<-readDone

	key, _ := enginecache.PageCacheKey(enginecache.ReadRequest{
		ConnectionID: connID, Path: path, PageSize: req.PageSize, Cursor: req.Cursor,
	})
	if _, ok := d.cache.ReadPage(key); ok {
		t.Error("a Read racing a concurrent InvalidateAfterMutation must not cache its own stale result")
	}
}

// Invalidate's two scopes: "pages" drops only L2, keeping the stale count mark; anything else drops
// both.
func TestDispatcher_Invalidate_ScopeRouting(t *testing.T) {
	d, _ := newDispatcher()
	const connID, path = "conn-inv", "database:app/table:t"
	filter := "x = 1"

	seed := func() string {
		req := ReadRequestWire{ConnectionID: connID, Path: path, PageSize: 10, Cursor: model.PageCursor{Mode: "offset"}}
		key, label := enginecache.PageCacheKey(enginecache.ReadRequest{ConnectionID: connID, Path: path, PageSize: 10, Cursor: req.Cursor})
		d.cache.StorePage(key, label, enginecache.ReadRequest{ConnectionID: connID, Path: path, PageSize: 10, Cursor: req.Cursor}, page.TabularPage{ByteSize: 5})
		d.cache.StoreCount(connID, path, &filter, 7, true)
		return key
	}

	key := seed()
	d.Invalidate(InvalidateRequestWire{ConnectionID: connID, Path: path, Scope: "pages"})
	if _, ok := d.cache.ReadPage(key); ok {
		t.Error("scope=pages must drop the cached page")
	}
	if _, ok := d.cache.Count(connID, path, &filter); !ok {
		t.Error("scope=pages must leave the count intact")
	}

	key = seed()
	d.Invalidate(InvalidateRequestWire{ConnectionID: connID, Path: path})
	if _, ok := d.cache.ReadPage(key); ok {
		t.Error("the default scope must drop the cached page")
	}
	if _, ok := d.cache.Count(connID, path, &filter); ok {
		t.Error("the default scope must drop the count too")
	}
}

type opIDFake struct{ dataFakeAdapter }

func (*opIDFake) Count(context.Context, adapters.CountRequest, *adapters.OpCtx) (adapters.CountResult, error) {
	return adapters.CountResult{Value: 1, Exact: true}, nil
}

func (*opIDFake) DownloadObject(context.Context, model.ObjectDownloadRequest, *adapters.OpCtx) (model.ObjectTransferResult, error) {
	return model.ObjectTransferResult{Bytes: 1}, nil
}

// Count, Mutate and ObjectDownload take no opId from the renderer: Go mints a UUIDv7 for each.
func TestDispatcher_EmptyOpIDMinted(t *testing.T) {
	d, host := newDispatcher()
	fake := &opIDFake{dataFakeAdapter{mutateFn: func() (model.MutationResult, error) { return model.MutationResult{}, nil }}}
	adapters.SetLiveAdapter(testConnID, fake)
	defer adapters.DeleteLiveAdapter(testConnID)
	events, unsubscribe := host.Subscribe()
	defer unsubscribe()

	ctx := context.Background()
	path := readReq(10).Path
	if _, err := d.Count(ctx, CountRequestWire{ConnectionID: testConnID, Path: path, Refresh: true}); err != nil {
		t.Fatalf("Count: %v", err)
	}
	del := []model.MutationRowOp{{Kind: "delete", Key: model.RowValues{{Name: "id", Value: strp("1")}}}}
	if _, err := d.Mutate(ctx, MutateRequestWire{ConnectionID: testConnID, Path: path, Ops: del}); err != nil {
		t.Fatalf("Mutate: %v", err)
	}
	if _, err := d.ObjectDownload(ctx, ObjectDownloadRequestWire{ConnectionID: testConnID, Path: path, DestPath: "/tmp/x"}); err != nil {
		t.Fatalf("ObjectDownload: %v", err)
	}
	for _, kind := range []string{"count", "mutate", "transfer"} {
		e := <-events
		var p opStartPayload
		if err := json.Unmarshal(e.Payload, &p); err != nil || e.Topic != oplog.DbEventOpStart || p.Kind != kind {
			t.Fatalf("event %+v (%v), want op:start for %s", e, err, kind)
		}
		if u, err := uuid.Parse(p.OpID); err != nil || u.Version() != 7 {
			t.Errorf("%s op id %q is not a v7 UUID", kind, p.OpID)
		}
		<-events // op:end
	}
}
