package postgres

import (
	"context"

	"github.com/jackc/pgx/v5"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/relational"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

func init() {
	adapters.Register("postgres", func(deps adapters.Deps) (adapters.Adapter, error) {
		return &Adapter{deps: deps}, nil
	})
}

// connState holds fields Connect/Disconnect write while ops read; guarded via adapters.Guarded.
type connState = relational.ConnState[*ConnSet]

// Adapter is the postgres adapter.
type Adapter struct {
	deps adapters.Deps

	state adapters.Guarded[connState]

	tracker adapters.QueryTracker[RunningQuery]
}

// setConnSet writes ConnSet/Cfg before anything opens, so Disconnect reaches the handle.
func (a *Adapter) setConnSet(connSet *ConnSet, cfg *model.ResolvedConnectionConfig) {
	a.state.Update(func(s *connState) { s.ConnSet = connSet; s.Cfg = cfg })
}

// setConnected is Connect's locked write of the fields a successful probe fills.
func (a *Adapter) setConnected(primaryDatabase string, readOnly bool) {
	a.state.Update(func(s *connState) { s.PrimaryDatabase = primaryDatabase; s.ReadOnly = readOnly })
}

// clearConnected is Disconnect's locked write after CloseAll returns; readOnly stays set.
func (a *Adapter) clearConnected() {
	a.state.Update(func(s *connState) { s.ConnSet = nil; s.PrimaryDatabase = "" })
}

func (a *Adapter) Kind() string        { return "postgres" }
func (a *Adapter) Caps() adapters.Caps { return caps }

// Connect opens the connection set and probes the primary database.
func (a *Adapter) Connect(ctx context.Context, cfg model.ResolvedConnectionConfig, op *adapters.OpCtx) (adapters.ConnectInfo, error) {
	connSet := NewConnSet(cfg, a.deps.Log)
	a.setConnSet(connSet, &cfg)

	conn, release, err := connSet.Primary(ctx)
	if err != nil {
		_ = a.Disconnect(context.Background())
		return adapters.ConnectInfo{}, err
	}

	var serverVersion, database, encoding string
	found := false
	execErr := execFor(conn, op, a.trackerFor(op.OpID))(ctx,
		`SELECT version() AS version, current_database() AS database,
		        current_setting('server_encoding') AS encoding`, nil,
		func(rows pgx.Rows) error {
			found = true
			return rows.Scan(&serverVersion, &database, &encoding)
		})
	if execErr != nil {
		// release() must run before Disconnect: CloseAll takes this entry's lock, not reentrant.
		release()
		_ = a.Disconnect(context.Background())
		return adapters.ConnectInfo{}, execErr
	}
	if !found {
		release()
		_ = a.Disconnect(context.Background())
		return adapters.ConnectInfo{}, adapters.Contract("connect probe returned no rows", nil)
	}
	release()

	a.setConnected(database, cfg.ReadOnly)

	return adapters.ConnectInfo{
		ServerVersion: serverVersion,
		Details:       map[string]string{"database": database, "encoding": encoding},
	}, nil
}

// Disconnect delegates to relational.Disconnect: cancel, then drain bounded by ctx.
func (a *Adapter) Disconnect(ctx context.Context) error {
	return relational.Disconnect(ctx, a.tracker.Snapshot(), a.Cancel, a.tracker.Drain, a.state.Load().ConnSet,
		func(cs *ConnSet, ctx context.Context) { cs.CloseAll(ctx) }, a.clearConnected)
}

// requireClient returns a connection and a release func; the per-connection lock holds until then.
func (a *Adapter) requireClient(ctx context.Context, database string) (*trackedConn, func(), error) {
	connSet, err := adapters.RequireConnected(a.state.Load().ConnSet)
	if err != nil {
		return nil, nil, err
	}
	return connSet.Acquire(ctx, database)
}

// Ping is adapters.Pinger: one primary round trip; a failed ping closes the pgx conn, next Acquire
// redials.
func (a *Adapter) Ping(ctx context.Context) error {
	conn, release, err := a.requireClient(ctx, "")
	if err != nil {
		return err
	}
	defer release()
	if err := conn.Ping(ctx); err != nil {
		return adapters.PingFailure(mapError(err))
	}
	return nil
}

// Children lists one tree level.
func (a *Adapter) Children(ctx context.Context, path model.NodePath, op *adapters.OpCtx) (adapters.TreeChildren, error) {
	segments := path.Segments

	if len(segments) == 0 {
		conn, release, err := a.requireClient(ctx, "")
		if err != nil {
			return adapters.TreeChildren{}, err
		}
		defer release()
		nodes, err := listDatabases(ctx, execFor(conn, op, a.trackerFor(op.OpID)), a.state.Load().PrimaryDatabase)
		if err != nil {
			return adapters.TreeChildren{}, err
		}
		return adapters.TreeChildren{Nodes: nodes}, nil
	}

	databaseSegment := segments[0]
	if databaseSegment.Kind != "database" {
		return adapters.TreeChildren{}, adapters.UnexpectedPathKind(0, databaseSegment.Kind)
	}
	conn, release, err := a.requireClient(ctx, databaseSegment.Name)
	if err != nil {
		return adapters.TreeChildren{}, err
	}
	defer release()
	exec := execFor(conn, op, a.trackerFor(op.OpID))

	if len(segments) == 1 {
		nodes, err := listSchemas(ctx, exec, databaseSegment.Name)
		if err != nil {
			return adapters.TreeChildren{}, err
		}
		return adapters.TreeChildren{Nodes: nodes}, nil
	}

	schemaSegment := segments[1]
	if schemaSegment.Kind != "schema" {
		return adapters.TreeChildren{}, adapters.UnexpectedPathKind(1, schemaSegment.Kind)
	}

	if len(segments) == 2 {
		nodes, err := listRelationsAndFunctions(ctx, exec, databaseSegment.Name, schemaSegment.Name)
		if err != nil {
			return adapters.TreeChildren{}, err
		}
		return adapters.TreeChildren{Nodes: nodes}, nil
	}

	objectSegment := segments[2]
	if len(segments) == 3 {
		if objectSegment.Kind == "table" {
			nodes, err := listPartitions(ctx, exec, databaseSegment.Name, schemaSegment.Name, objectSegment.Name)
			if err != nil {
				return adapters.TreeChildren{}, err
			}
			return adapters.TreeChildren{Nodes: nodes}, nil
		}
		return adapters.LeafChildren(objectSegment.Kind, leafObjectKinds)
	}

	return adapters.TreeChildren{}, adapters.Contract("unrecognized path depth", nil)
}

var leafObjectKinds = map[string]bool{"sequence": true, "function": true, "view": true, "matview": true}

// Describe returns columns, keys and indexes for one object.
func (a *Adapter) Describe(ctx context.Context, path model.NodePath, op *adapters.OpCtx) (model.ObjectMeta, error) {
	// Object segment stays kind-unconstrained: the reported Kind is the catalog's,
	// never the path's.
	segs, err := adapters.RequirePath(path, "describe", adapters.Seg("database"), adapters.Seg("schema"), adapters.AnySeg("table"))
	if err != nil {
		return model.ObjectMeta{}, err
	}
	databaseSegment, schemaSegment, objectSegment := segs[0], segs[1], segs[2]

	conn, release, err := a.requireClient(ctx, databaseSegment.Name)
	if err != nil {
		return model.ObjectMeta{}, err
	}
	defer release()
	exec := execFor(conn, op, a.trackerFor(op.OpID))

	info, err := getRelationInfo(ctx, exec, schemaSegment.Name, objectSegment.Name)
	if err != nil {
		return model.ObjectMeta{}, err
	}
	if info.Kind == "" {
		return model.ObjectMeta{}, adapters.New(adapters.CodeNotFound, "relation \""+schemaSegment.Name+"\".\""+objectSegment.Name+"\" not found", nil)
	}
	// Sequential: these share one connection and pgx does not support concurrent queries on it.
	rawColumns, err := listColumns(ctx, exec, schemaSegment.Name, objectSegment.Name)
	if err != nil {
		return model.ObjectMeta{}, err
	}
	indexes, err := listIndexes(ctx, exec, info.OID)
	if err != nil {
		return model.ObjectMeta{}, err
	}
	foreignKeys, err := listForeignKeys(ctx, exec, info.OID, databaseSegment.Name)
	if err != nil {
		return model.ObjectMeta{}, err
	}
	referencedBy, err := listReferencedBy(ctx, exec, info.OID, databaseSegment.Name)
	if err != nil {
		return model.ObjectMeta{}, err
	}
	primaryKey := adapters.PrimaryKeyFromIndexes(indexes)
	columns := adapters.MarkPrimaryKey(rawColumns, primaryKey)
	adapters.MarkNested(columns, typeClassFor)
	if err := markNestedTypes(ctx, exec, info.OID, columns); err != nil {
		return model.ObjectMeta{}, err
	}

	return model.ObjectMeta{
		Path: model.EncodePath(path.Segments), Kind: info.Kind, Name: objectSegment.Name,
		QualifiedName: schemaSegment.Name + "." + objectSegment.Name, Columns: columns,
		PrimaryKey: primaryKey, ForeignKeys: foreignKeys, ReferencedBy: referencedBy,
		Indexes: indexes, RowEstimate: intPtrFrom(info.RowEstimate), Comment: info.Comment,
	}, nil
}

// SchemaColumns is Describe's schema-wide sibling: every relation with its columns, one round trip.
func (a *Adapter) SchemaColumns(ctx context.Context, path model.NodePath, op *adapters.OpCtx) ([]model.RelationColumns, error) {
	segs, err := adapters.RequirePath(path, "schemaColumns", adapters.Seg("database"), adapters.Seg("schema"))
	if err != nil {
		return nil, err
	}
	databaseSegment, schemaSegment := segs[0], segs[1]

	conn, release, err := a.requireClient(ctx, databaseSegment.Name)
	if err != nil {
		return nil, err
	}
	defer release()
	exec := execFor(conn, op, a.trackerFor(op.OpID))
	return listSchemaColumns(ctx, exec, schemaSegment.Name)
}

func intPtrFrom(v *int64) *int {
	if v == nil {
		return nil
	}
	n := int(*v)
	return &n
}

var definitionSupportedKinds = map[string]bool{"table": true, "view": true, "matview": true}

// Definition returns the object's definition.
func (a *Adapter) Definition(ctx context.Context, path model.NodePath, op *adapters.OpCtx) (model.ObjectDefinition, error) {
	// Object segment unconstrained, as in Describe; definitionSupportedKinds narrows it.
	segs, err := adapters.RequirePath(path, "definition", adapters.Seg("database"), adapters.Seg("schema"), adapters.AnySeg("table"))
	if err != nil {
		return model.ObjectDefinition{}, err
	}
	databaseSegment, schemaSegment, objectSegment := segs[0], segs[1], segs[2]
	if !definitionSupportedKinds[objectSegment.Kind] {
		return model.ObjectDefinition{}, adapters.Unsupported("postgres", "definition for "+objectSegment.Kind)
	}

	conn, release, err := a.requireClient(ctx, databaseSegment.Name)
	if err != nil {
		return model.ObjectDefinition{}, err
	}
	defer release()
	exec := execFor(conn, op, a.trackerFor(op.OpID))
	return buildDefinition(ctx, exec, path.Segments, schemaSegment.Name, objectSegment.Kind, objectSegment.Name)
}

// Read returns one page of rows.
func (a *Adapter) Read(ctx context.Context, req adapters.ReadRequest, op *adapters.OpCtx) (page.Page, error) {
	// Unlike Describe/Definition, the object segment is kind-checked: Read targets only
	// table/view/matview.
	segs, err := adapters.RequirePath(req.Path, "read", adapters.Seg("database"), adapters.Seg("schema"), adapters.Seg("table", "table", "view", "matview"))
	if err != nil {
		return nil, err
	}
	databaseSegment, schemaSegment, objectSegment := segs[0], segs[1], segs[2]
	if err := assertReadOnlyFilterSortSafe(a.state.Load().ReadOnly, req.Filter, req.Sort); err != nil {
		return nil, err
	}
	conn, release, err := a.requireClient(ctx, databaseSegment.Name)
	if err != nil {
		return nil, err
	}
	defer release()
	target, err := getReadTarget(ctx, execFor(conn, op, a.trackerFor(op.OpID)), schemaSegment.Name, objectSegment.Name)
	if err != nil {
		return nil, err
	}
	if req.StatementTimeout > 0 {
		restore, err := setSessionTimeout(ctx, conn, op, a.trackerFor(op.OpID), req.StatementTimeout)
		if err != nil {
			return nil, err
		}
		defer restore()
	}
	result, err := readPage(ctx, conn, op, a.trackerFor(op.OpID), target, readReq{
		Projection: req.Projection, Filter: req.Filter, Sort: req.Sort, PageSize: req.PageSize, Cursor: req.Cursor,
		Conditions:      req.Conditions,
		NoImplicitOrder: req.NoImplicitOrder,
	})
	if err != nil {
		return nil, timeoutError(ctx, req.StatementTimeout, err)
	}
	return result, nil
}

// Count returns a row count, resolving only the qualified name, not getReadTarget's three catalog
// queries.
func (a *Adapter) Count(ctx context.Context, req adapters.CountRequest, op *adapters.OpCtx) (adapters.CountResult, error) {
	segs, err := adapters.RequirePath(req.Path, "count", adapters.Seg("database"), adapters.Seg("schema"), adapters.Seg("table", "table", "view", "matview"))
	if err != nil {
		return adapters.CountResult{}, err
	}
	databaseSegment, schemaSegment, objectSegment := segs[0], segs[1], segs[2]
	if err := assertReadOnlyFilterSortSafe(a.state.Load().ReadOnly, req.Filter, nil); err != nil {
		return adapters.CountResult{}, err
	}
	conn, release, err := a.requireClient(ctx, databaseSegment.Name)
	if err != nil {
		return adapters.CountResult{}, err
	}
	defer release()
	track := a.trackerFor(op.OpID)
	target := QualifiedName{Schema: schemaSegment.Name, Relation: objectSegment.Name}
	var columns []model.ColumnMeta
	if len(req.Conditions) > 0 {
		// Conditions need column metadata (types, binary detection), unlike a bare count.
		rt, err := getReadTarget(ctx, execFor(conn, op, track), schemaSegment.Name, objectSegment.Name)
		if err != nil {
			return adapters.CountResult{}, err
		}
		columns = rt.Columns
	}
	if req.StatementTimeout > 0 {
		restore, err := setSessionTimeout(ctx, conn, op, track, req.StatementTimeout)
		if err != nil {
			return adapters.CountResult{}, err
		}
		defer restore()
	}
	res, err := countRows(ctx, conn, op, track, target, req.Filter, req.Conditions, columns)
	if err != nil {
		return adapters.CountResult{}, timeoutError(ctx, req.StatementTimeout, err)
	}
	return res, nil
}

// Preview renders the mutation statements without executing.
func (a *Adapter) Preview(plan model.MutationPlan) ([]string, error) {
	return preview(plan)
}

// Mutate commits the plan in one transaction.
func (a *Adapter) Mutate(ctx context.Context, plan model.MutationPlan, op *adapters.OpCtx) (model.MutationResult, error) {
	if len(plan.Path.Segments) == 0 || plan.Path.Segments[0].Kind != "database" {
		return model.MutationResult{}, adapters.Contract("unexpected root path segment kind", nil)
	}
	conn, release, err := a.requireClient(ctx, plan.Path.Segments[0].Name)
	if err != nil {
		return model.MutationResult{}, err
	}
	defer release()
	return mutate(ctx, conn, op, a.trackerFor(op.OpID), a.state.Load().ReadOnly, plan)
}

// Execute runs the console batch.
func (a *Adapter) Execute(ctx context.Context, req model.ConsoleRequest, op *adapters.OpCtx) ([]page.Page, error) {
	database := ""
	if len(req.Path.Segments) > 0 && req.Path.Segments[0].Kind == "database" {
		database = req.Path.Segments[0].Name
	}
	conn, release, err := a.requireClient(ctx, database)
	if err != nil {
		return nil, err
	}
	defer release()
	// Reported on failure too: an error inside a transaction leaves it open and aborted.
	defer reportTransaction(conn, op)
	return execute(ctx, conn, op, a.trackerFor(op.OpID), a.state.Load().ReadOnly || req.ReadOnly, a.state.Load().ReadOnly, req.Statements, req.Params, adapters.ConsoleCapFor(req), req.StatementTimeout)
}

// DownloadObject is never reached: Caps.FileTransfer is false.
func (a *Adapter) DownloadObject(ctx context.Context, req model.ObjectDownloadRequest, op *adapters.OpCtx) (model.ObjectTransferResult, error) {
	return model.ObjectTransferResult{}, adapters.Unsupported("postgres", "file transfer")
}

// KeyTypes is unreachable: Caps.KeyTypes is false.
func (a *Adapter) KeyTypes(ctx context.Context, paths []model.NodePath, op *adapters.OpCtx) ([]string, error) {
	return nil, adapters.Unsupported("postgres", "key types")
}

// Cancel cancels the in-flight op server-side.
func (a *Adapter) Cancel(ctx context.Context, opID string) (bool, error) {
	running, ok := a.tracker.PopRunningWith(opID, func(q RunningQuery) {
		if q.Guard != nil {
			q.Guard.BeginCancel()
		}
	})
	if ok && running.Guard != nil {
		defer running.Guard.EndCancel()
	}
	cfg := a.state.Load().Cfg
	if !ok || cfg == nil {
		return false, nil
	}
	ctx, cancel := context.WithTimeout(ctx, cancelTimeout)
	defer cancel()

	connConfig, err := buildConfig(*cfg, "", a.deps.Log)
	if err != nil {
		a.deps.Log("warn", "postgres cancel("+opID+") failed: "+err.Error())
		return false, nil
	}
	side, err := pgx.ConnectConfig(ctx, connConfig)
	if err != nil {
		a.deps.Log("warn", "postgres cancel("+opID+") failed: "+err.Error())
		return false, nil
	}
	defer side.Close(context.Background())

	var cancelled bool
	if err := side.QueryRow(ctx, "SELECT pg_cancel_backend($1)", running.BackendPID).Scan(&cancelled); err != nil {
		a.deps.Log("warn", "postgres cancel("+opID+") failed: "+err.Error())
		return false, nil
	}
	return cancelled, nil
}

// trackerFor registers the running query; its release checks identity, since opId is shared.
func (a *Adapter) trackerFor(opID string) TrackQuery {
	return a.tracker.TrackerFor(opID)
}
