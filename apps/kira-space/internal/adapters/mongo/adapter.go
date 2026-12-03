package mongo

import (
	"context"
	"time"

	"go.mongodb.org/mongo-driver/v2/bson"
	mongodriver "go.mongodb.org/mongo-driver/v2/mongo"
	"go.mongodb.org/mongo-driver/v2/mongo/readpref"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

func init() {
	adapters.Register("mongodb", func(deps adapters.Deps) (adapters.Adapter, error) {
		return &Adapter{deps: deps}, nil
	})
}

// disconnectTimeout bounds client.Disconnect: without a deadline the driver waits for every in-use
// connection, and Router.Connect's reconnect path passes an unbounded ctx.
const disconnectTimeout = 10 * time.Second

// connState holds the fields Connect/Disconnect write while ops read them (client, defaultDatabase,
// readOnly). Guarded via adapters.Guarded.
type connState struct {
	client          *mongodriver.Client
	defaultDatabase *string
	readOnly        bool
}

// Adapter is index.ts's MongoAdapter: one pooled *mongo.Client (the driver pool handles concurrency;
// client.Database(name) is a cheap handle, so no ConnSet/LRU).
type Adapter struct {
	deps adapters.Deps

	state adapters.Guarded[connState]

	// tracker registers every detached driver call so Disconnect can Snapshot, cancel and Drain. The
	// per-call handle's cancel stops the call itself, which killOp cannot between cursor batches or before
	// dispatch.
	tracker adapters.QueryTracker[*queryHandle]
}

// setConnected is Connect's own locked write of every field a successful connect fills in (F3).
func (a *Adapter) setConnected(client *mongodriver.Client, defaultDatabase *string, readOnly bool) {
	a.state.Update(func(s *connState) {
		s.client = client
		s.defaultDatabase = defaultDatabase
		s.readOnly = readOnly
	})
}

// clearConnected is Disconnect's own locked write, once client.Disconnect (a real network call, run
// with no lock held) has returned (F3).
func (a *Adapter) clearConnected() {
	a.state.Update(func(s *connState) {
		s.client = nil
		s.defaultDatabase = nil
	})
}

// queryHandle is one tracked driver call's identity (pointer-unique, so a stale release never
// deletes a later registration for the same op) and its cancel path.
type queryHandle struct {
	ctx    context.Context
	cancel context.CancelFunc
}

// TrackQuery registers one driver call and returns its release and handle; runTracked consumes both.
type TrackQuery func() (release func(), h *queryHandle)

// trackerFor is Read/Count/Mutate/Execute's own registration hook.
func (a *Adapter) trackerFor(opID string) TrackQuery {
	register := a.tracker.TrackerFor(opID)
	return func() (func(), *queryHandle) {
		ctx, cancel := context.WithCancel(context.Background())
		h := &queryHandle{ctx: ctx, cancel: cancel}
		release := register(h)
		return func() {
			release()
			cancel()
		}, h
	}
}

// runTracked runs issue under RunWithAbortRace on a ctx Cancel can stop; RunWithAbortRace's detached ctx
// has no cancel path, so a Stop between cursor batches would leave the fetch running.
func runTracked[T any](ctx context.Context, track TrackQuery, issue func(context.Context) (T, error)) (T, error) {
	release, h := track()
	return adapters.RunWithAbortRace(ctx, release, func(qctx context.Context) (T, error) {
		qctx, cancel := context.WithCancel(qctx)
		defer cancel()
		defer context.AfterFunc(h.ctx, cancel)()
		return issue(qctx)
	})
}

func (a *Adapter) Kind() string        { return "mongodb" }
func (a *Adapter) Caps() adapters.Caps { return caps }

type buildInfoResult struct {
	Version string `bson:"version"`
}

// Connect is index.ts's connect.
func (a *Adapter) Connect(ctx context.Context, cfg model.ResolvedConnectionConfig, op *adapters.OpCtx) (adapters.ConnectInfo, error) {
	handle, err := Connect(ctx, cfg, a.deps.Log)
	if err != nil {
		return adapters.ConnectInfo{}, err
	}

	var info buildInfoResult
	err = handle.Client.Database("admin").RunCommand(ctx, bson.D{{Key: "buildInfo", Value: 1}}).Decode(&info)
	if err != nil {
		_ = handle.Client.Disconnect(context.Background())
		return adapters.ConnectInfo{}, mapError(err)
	}
	// buildInfo needs no auth before 8.0; this fails with Unauthorized on any auth-enabled server
	// when no credentials were sent, and returns an empty list for a user with no privileges.
	err = handle.Client.Database("admin").RunCommand(ctx, bson.D{
		{Key: "listDatabases", Value: 1}, {Key: "nameOnly", Value: true}, {Key: "authorizedDatabases", Value: true},
	}).Err()
	if err != nil {
		_ = handle.Client.Disconnect(context.Background())
		return adapters.ConnectInfo{}, mapError(err)
	}

	a.setConnected(handle.Client, handle.DefaultDatabase, cfg.ReadOnly)

	version := info.Version
	if version == "" {
		version = "unknown"
	}
	var details map[string]string
	if handle.DefaultDatabase != nil {
		details = map[string]string{"database": *handle.DefaultDatabase}
	}
	return adapters.ConnectInfo{ServerVersion: "MongoDB " + version, Details: details}, nil
}

// Disconnect is index.ts's disconnect.
func (a *Adapter) Disconnect(ctx context.Context) error {
	// Cancel every still-running tracked query server-side (killOp) before Drain.
	for _, opID := range a.tracker.Snapshot() {
		_, _ = a.Cancel(ctx, opID)
	}
	a.tracker.Drain(ctx)

	if client := a.state.Load().client; client != nil {
		disconnectCtx, cancel := context.WithTimeout(context.WithoutCancel(ctx), disconnectTimeout)
		_ = client.Disconnect(disconnectCtx)
		cancel()
	}
	a.clearConnected()
	return nil
}

// Ping is adapters.Pinger: a primary-preference ping.
func (a *Adapter) Ping(ctx context.Context) error {
	client, err := a.requireClient()
	if err != nil {
		return err
	}
	if err := client.Ping(ctx, readpref.Primary()); err != nil {
		return adapters.PingFailure(mapError(err))
	}
	return nil
}

func (a *Adapter) requireClient() (*mongodriver.Client, error) {
	return adapters.RequireConnected(a.state.Load().client)
}

func (a *Adapter) dbFor(name string) (*mongodriver.Database, error) {
	client, err := a.requireClient()
	if err != nil {
		return nil, err
	}
	return client.Database(name), nil
}

// Children is index.ts's children.
func (a *Adapter) Children(ctx context.Context, path model.NodePath, op *adapters.OpCtx) (adapters.TreeChildren, error) {
	segments := path.Segments
	if len(segments) == 0 {
		client, err := a.requireClient()
		if err != nil {
			return adapters.TreeChildren{}, err
		}
		nodes, err := listDatabases(ctx, client)
		if err != nil {
			return adapters.TreeChildren{}, err
		}
		return adapters.TreeChildren{Nodes: nodes}, nil
	}

	databaseSegment := segments[0]
	if databaseSegment.Kind != "database" {
		return adapters.TreeChildren{}, adapters.UnexpectedPathKind(0, databaseSegment.Kind)
	}
	db, err := a.dbFor(databaseSegment.Name)
	if err != nil {
		return adapters.TreeChildren{}, err
	}

	if len(segments) == 1 {
		nodes, err := listCollections(ctx, db)
		if err != nil {
			return adapters.TreeChildren{}, err
		}
		return adapters.TreeChildren{Nodes: nodes}, nil
	}

	objectSegment := segments[1]
	// Rule 5 (Adapter doc comment): Children returns [] for a leaf, never an error.
	if len(segments) == 2 {
		if objectSegment.Kind != "collection" {
			return adapters.TreeChildren{}, adapters.New(adapters.CodeNotFound, "unexpected object kind: "+objectSegment.Kind, nil)
		}
		return adapters.TreeChildren{Nodes: []model.TreeNode{}}, nil
	}

	return adapters.TreeChildren{}, adapters.Contract("unrecognized path depth", nil)
}

// requireTwoSegmentObjectPath is the shared database/collection check; both kinds are exact because
// Describe/Definition never branch on the object Kind.
func requireTwoSegmentObjectPath(path model.NodePath, opName string) (databaseSegment, objectSegment model.PathSegment, err error) {
	segs, err := adapters.RequirePath(path, opName, adapters.Seg("database"), adapters.Seg("collection"))
	if err != nil {
		return model.PathSegment{}, model.PathSegment{}, err
	}
	return segs[0], segs[1], nil
}

// Describe is a stub: Mongo has no FK navigation and a document tab never calls describe().
func (a *Adapter) Describe(ctx context.Context, path model.NodePath, op *adapters.OpCtx) (model.ObjectMeta, error) {
	databaseSegment, objectSegment, err := requireTwoSegmentObjectPath(path, "describe")
	if err != nil {
		return model.ObjectMeta{}, err
	}
	db, err := a.dbFor(databaseSegment.Name)
	if err != nil {
		return model.ObjectMeta{}, err
	}
	indexes, err := describeIndexes(ctx, db, objectSegment.Name)
	if err != nil {
		return model.ObjectMeta{}, err
	}
	indexMetas := make([]model.IndexMeta, len(indexes))
	for i, idx := range indexes {
		indexMetas[i] = model.IndexMeta{
			Name: idx.Name, Columns: idx.Columns, Unique: idx.Unique,
			Primary: idx.Name == "_id_", Method: nil,
		}
	}
	return model.ObjectMeta{
		Path: model.EncodePath(path.Segments), Kind: "collection", Name: objectSegment.Name,
		QualifiedName: databaseSegment.Name + "." + objectSegment.Name,
		Columns:       []model.ColumnMeta{}, PrimaryKey: nil,
		ForeignKeys: []model.ForeignKeyMeta{}, ReferencedBy: []model.ForeignKeyMeta{},
		Indexes: indexMetas, RowEstimate: nil, Comment: nil,
	}, nil
}

// Unreachable: caps.SchemaColumns is false. Completion samples loaded documents instead.
func (a *Adapter) SchemaColumns(ctx context.Context, path model.NodePath, op *adapters.OpCtx) ([]model.RelationColumns, error) {
	return nil, adapters.Unsupported("mongodb", "schemaColumns")
}

// Definition is index.ts's definition.
func (a *Adapter) Definition(ctx context.Context, path model.NodePath, op *adapters.OpCtx) (model.ObjectDefinition, error) {
	databaseSegment, objectSegment, err := requireTwoSegmentObjectPath(path, "definition")
	if err != nil {
		return model.ObjectDefinition{}, err
	}
	db, err := a.dbFor(databaseSegment.Name)
	if err != nil {
		return model.ObjectDefinition{}, err
	}
	return buildDefinition(ctx, db, path.Segments, databaseSegment.Name, objectSegment.Name)
}

func (a *Adapter) resolveCollectionTarget(path model.NodePath) (db *mongodriver.Database, collection string, err error) {
	databaseSegment, objectSegment, err := requireTwoSegmentObjectPath(path, "read")
	if err != nil {
		return nil, "", err
	}
	db, err = a.dbFor(databaseSegment.Name)
	if err != nil {
		return nil, "", err
	}
	return db, objectSegment.Name, nil
}

// Read is index.ts's read.
func (a *Adapter) Read(ctx context.Context, req adapters.ReadRequest, op *adapters.OpCtx) (page.Page, error) {
	if err := adapters.RejectConditions("mongodb", req.Conditions); err != nil {
		return nil, err
	}
	db, collection, err := a.resolveCollectionTarget(req.Path)
	if err != nil {
		return nil, err
	}
	result, err := readPage(ctx, db, collection, readReq{
		Projection: req.Projection, Filter: req.Filter, Sort: req.Sort,
		PageSize: req.PageSize, Cursor: req.Cursor,
	}, op, a.trackerFor(op.OpID))
	if err != nil {
		return nil, err
	}
	return result, nil
}

// Count is index.ts's count.
func (a *Adapter) Count(ctx context.Context, req adapters.CountRequest, op *adapters.OpCtx) (adapters.CountResult, error) {
	if err := adapters.RejectConditions("mongodb", req.Conditions); err != nil {
		return adapters.CountResult{}, err
	}
	db, collection, err := a.resolveCollectionTarget(req.Path)
	if err != nil {
		return adapters.CountResult{}, err
	}
	return countRows(ctx, db, collection, req.Filter, op, a.trackerFor(op.OpID))
}

// Preview is index.ts's preview.
func (a *Adapter) Preview(plan model.MutationPlan) ([]string, error) {
	return preview(plan)
}

// Mutate is index.ts's mutate.
func (a *Adapter) Mutate(ctx context.Context, plan model.MutationPlan, op *adapters.OpCtx) (model.MutationResult, error) {
	if len(plan.Path.Segments) == 0 || plan.Path.Segments[0].Kind != "database" {
		return model.MutationResult{}, adapters.Contract("unexpected root path segment kind", nil)
	}
	db, err := a.dbFor(plan.Path.Segments[0].Name)
	if err != nil {
		return model.MutationResult{}, err
	}
	return mutateDB(ctx, db, op, a.state.Load().readOnly, plan, a.trackerFor(op.OpID))
}

// Execute is index.ts's execute.
func (a *Adapter) Execute(ctx context.Context, req model.ConsoleRequest, op *adapters.OpCtx) ([]page.Page, error) {
	if err := adapters.RefuseParams("mongodb", req); err != nil {
		return nil, err
	}
	dbName := a.state.Load().defaultDatabase
	if len(req.Path.Segments) > 0 && req.Path.Segments[0].Kind == "database" {
		name := req.Path.Segments[0].Name
		dbName = &name
	}
	if dbName == nil {
		return nil, adapters.T(adapters.CodeNotFound, "backend.studio.adapter.mongoNoDatabase.body", nil, nil)
	}
	db, err := a.dbFor(*dbName)
	if err != nil {
		return nil, err
	}
	return execute(ctx, db, a.state.Load().readOnly, op, req.Statements, a.trackerFor(op.OpID), adapters.ConsoleCapFor(req))
}

// DownloadObject is index.ts's downloadObject — caps.FileTransfer is false, so no UI ever offers
// Download for mongodb; never reached.
func (a *Adapter) DownloadObject(ctx context.Context, req model.ObjectDownloadRequest, op *adapters.OpCtx) (model.ObjectTransferResult, error) {
	return model.ObjectTransferResult{}, adapters.Unsupported("mongodb", "file transfer")
}

// KeyTypes — caps.KeyTypes is false; unreachable. A collection's documents have no per-item
// engine-level "type" the way a redis key does.
func (a *Adapter) KeyTypes(ctx context.Context, paths []model.NodePath, op *adapters.OpCtx) ([]string, error) {
	return nil, adapters.Unsupported("mongodb", "key types")
}

type currentOpEntry struct {
	// Not necessarily a plain number (can be a compound shard-qualified value) — round-tripped to
	// killOp verbatim rather than assumed to be any particular type.
	OpID any `bson:"opid"`
}

// Cancel is the fallback layer: RunWithAbortRace is the primary path; $currentOp + killOp (matched by the
// comment: opId tag) covers an op the client stopped waiting on. $currentOp with allUsers: false needs no
// special privilege.
func (a *Adapter) Cancel(ctx context.Context, opID string) (bool, error) {
	client := a.state.Load().client
	if client == nil {
		return false, nil
	}
	// killOp needs the command executing server-side; the handle covers the gaps (between getMore batches,
	// before dispatch). A killed op ends with the server's error, so cancel the handle only when killOp
	// found nothing.
	h, tracked := a.tracker.PopRunning(opID)
	killed := a.killOp(ctx, client, opID)
	if tracked && !killed {
		h.cancel()
	}
	return killed || tracked, nil
}

func (a *Adapter) killOp(ctx context.Context, client *mongodriver.Client, opID string) bool {
	admin := client.Database("admin")
	pipeline := mongodriver.Pipeline{
		{{Key: "$currentOp", Value: bson.D{{Key: "allUsers", Value: false}, {Key: "idleConnections", Value: false}}}},
		{{Key: "$match", Value: bson.D{{Key: "command.comment", Value: opID}}}},
	}
	cursor, err := admin.Aggregate(ctx, pipeline)
	if err != nil {
		a.deps.Log("warn", "mongodb cancel("+opID+") failed: "+err.Error())
		return false
	}
	defer cursor.Close(ctx)
	var ops []currentOpEntry
	if err := cursor.All(ctx, &ops); err != nil {
		a.deps.Log("warn", "mongodb cancel("+opID+") failed: "+err.Error())
		return false
	}
	killed := false
	for _, op := range ops {
		if op.OpID == nil {
			continue
		}
		if err := admin.RunCommand(ctx, bson.D{{Key: "killOp", Value: 1}, {Key: "op", Value: op.OpID}}).Err(); err != nil {
			a.deps.Log("warn", "mongodb cancel("+opID+") failed: "+err.Error())
			return false
		}
		killed = true
	}
	return killed
}
