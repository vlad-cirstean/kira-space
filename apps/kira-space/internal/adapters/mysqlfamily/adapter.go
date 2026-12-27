package mysqlfamily

import (
	"context"
	"database/sql"
	"regexp"
	"strconv"
	"sync/atomic"

	"github.com/go-sql-driver/mysql"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/relational"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// connState holds the fields Connect/Disconnect write while ops read them, guarded together via
// adapters.Guarded; shared with postgres.
type connState = relational.ConnState[*ConnSet]

// Adapter is the one implementation for MariaDB and MySQL, parameterized by a Profile and
// per-engine Caps.
type Adapter struct {
	deps    adapters.Deps
	profile Profile
	caps    adapters.Caps

	state adapters.Guarded[connState]

	// mariadbServer is set at Connect from VERSION(): the timeout variable depends on the server,
	// not the filed kind.
	mariadbServer atomic.Bool

	tracker adapters.QueryTracker[RunningQuery]
}

// setConnSet is Connect's locked write of ConnSet and Cfg together, before anything is opened.
func (a *Adapter) setConnSet(connSet *ConnSet, cfg *model.ResolvedConnectionConfig) {
	a.state.Update(func(s *connState) { s.ConnSet = connSet; s.Cfg = cfg })
}

// setConnected is Connect's locked write of the two fields only a successful probe fills.
func (a *Adapter) setConnected(primaryDatabase string, readOnly bool) {
	a.state.Update(func(s *connState) { s.PrimaryDatabase = primaryDatabase; s.ReadOnly = readOnly })
}

// clearConnected is Disconnect's locked write after CloseAll (a network call, no lock held);
// readOnly stays set deliberately.
func (a *Adapter) clearConnected() {
	a.state.Update(func(s *connState) { s.ConnSet = nil; s.PrimaryDatabase = "" })
}

// New constructs an Adapter for profile and caps; mariadb and mysql each call it from init().
func New(deps adapters.Deps, profile Profile, caps adapters.Caps) adapters.Adapter {
	return &Adapter{deps: deps, profile: profile, caps: caps}
}

func (a *Adapter) Kind() string        { return a.profile.Kind }
func (a *Adapter) Caps() adapters.Caps { return a.caps }

var mariadbVersionRE = regexp.MustCompile(`(?i)mariadb`)

// Connect opens the connection set and probes the primary database.
func (a *Adapter) Connect(ctx context.Context, cfg model.ResolvedConnectionConfig, op *adapters.OpCtx) (adapters.ConnectInfo, error) {
	connSet := NewConnSet(cfg, a.profile, a.deps.Log)
	a.setConnSet(connSet, &cfg)

	entry, release, err := connSet.Primary(ctx)
	if err != nil {
		_ = a.Disconnect(context.Background())
		return adapters.ConnectInfo{}, err
	}

	exec := execFor(entry, op, a.trackerFor(op.OpID))
	var serverVersion, charset string
	// DATABASE() is NULL with no default schema (valid; Validate allows it); scanning NULL into a
	// string failed Connect, so use sql.NullString.
	var database sql.NullString
	found := false
	err = exec(ctx, "SELECT VERSION() AS version, DATABASE() AS `database`, @@character_set_server AS charset", nil,
		func(rows *sql.Rows) error {
			found = true
			return rows.Scan(&serverVersion, &database, &charset)
		})
	if err != nil {
		// release() must run before Disconnect: CloseAll takes this entry's lock and sync.Mutex is
		// not reentrant.
		release()
		_ = a.Disconnect(context.Background())
		return adapters.ConnectInfo{}, err
	}
	if !found {
		release()
		_ = a.Disconnect(context.Background())
		return adapters.ConnectInfo{}, adapters.Contract("connect probe returned no rows", nil)
	}
	release()

	a.setConnected(database.String, cfg.ReadOnly)
	a.mariadbServer.Store(mariadbVersionRE.MatchString(serverVersion))

	// MySQL adapter against a MariaDB server (or vice versa) works with the same driver, so this
	// warns, not fails.
	if a.profile.Kind == "mysql" && mariadbVersionRE.MatchString(serverVersion) {
		a.deps.Log("warn", "mysql: connected server identifies as MariaDB ("+serverVersion+")")
	}

	return adapters.ConnectInfo{
		ServerVersion: a.profile.ServerLabel + " " + serverVersion,
		Details:       map[string]string{"database": database.String, "charset": charset},
	}, nil
}

// Disconnect delegates to relational.Disconnect: KILL QUERY over a side connection, then Drain
// bounded by ctx.
func (a *Adapter) Disconnect(ctx context.Context) error {
	return relational.Disconnect(ctx, a.tracker.Snapshot(), a.Cancel, a.tracker.Drain, a.state.Load().ConnSet,
		func(cs *ConnSet, ctx context.Context) { cs.CloseAll(ctx) }, a.clearConnected)
}

// requireEntry returns database's pinned connection and a release to call once; it holds the
// per-connection lock until then.
func (a *Adapter) requireEntry(ctx context.Context, database string) (Entry, func(), error) {
	connSet, err := adapters.RequireConnected(a.state.Load().ConnSet)
	if err != nil {
		return Entry{}, nil, err
	}
	return connSet.Acquire(ctx, database)
}

// Ping is adapters.Pinger: one round trip on the primary pinned connection.
func (a *Adapter) Ping(ctx context.Context) error {
	entry, release, err := a.requireEntry(ctx, "")
	if err != nil {
		return err
	}
	defer release()
	if err := entry.PingContext(ctx); err != nil {
		return adapters.PingFailure(mapError(err))
	}
	return nil
}

// Children lists one tree level.
func (a *Adapter) Children(ctx context.Context, path model.NodePath, op *adapters.OpCtx) (adapters.TreeChildren, error) {
	segments := path.Segments

	if len(segments) == 0 {
		entry, release, err := a.requireEntry(ctx, "")
		if err != nil {
			return adapters.TreeChildren{}, err
		}
		defer release()
		nodes, err := listDatabases(ctx, execFor(entry, op, a.trackerFor(op.OpID)), a.state.Load().PrimaryDatabase)
		if err != nil {
			return adapters.TreeChildren{}, err
		}
		return adapters.TreeChildren{Nodes: nodes}, nil
	}

	databaseSegment := segments[0]
	if databaseSegment.Kind != "database" {
		return adapters.TreeChildren{}, adapters.UnexpectedPathKind(0, databaseSegment.Kind)
	}
	entry, release, err := a.requireEntry(ctx, databaseSegment.Name)
	if err != nil {
		return adapters.TreeChildren{}, err
	}
	defer release()
	exec := execFor(entry, op, a.trackerFor(op.OpID))

	if len(segments) == 1 {
		nodes, err := listTablesAndRoutines(ctx, exec, databaseSegment.Name)
		if err != nil {
			return adapters.TreeChildren{}, err
		}
		return adapters.TreeChildren{Nodes: nodes}, nil
	}

	objectSegment := segments[1]
	if len(segments) == 2 {
		// Rule 5: a relation is a leaf, so Children returns [], not an error.
		return adapters.LeafChildren(objectSegment.Kind, leafObjectKinds)
	}

	return adapters.TreeChildren{}, adapters.Contract("unrecognized path depth", nil)
}

var leafObjectKinds = map[string]bool{"sequence": true, "function": true, "table": true, "view": true}

// Describe returns columns, keys and indexes for one object.
func (a *Adapter) Describe(ctx context.Context, path model.NodePath, op *adapters.OpCtx) (model.ObjectMeta, error) {
	// Object segment stays kind-unconstrained: the reported Kind is the catalog's,
	// never the path's.
	segs, err := adapters.RequirePath(path, "describe", adapters.Seg("database"), adapters.AnySeg("table"))
	if err != nil {
		return model.ObjectMeta{}, err
	}
	databaseSegment, objectSegment := segs[0], segs[1]
	entry, release, err := a.requireEntry(ctx, databaseSegment.Name)
	if err != nil {
		return model.ObjectMeta{}, err
	}
	defer release()
	exec := execFor(entry, op, a.trackerFor(op.OpID))

	rawColumns, err := listColumns(ctx, exec, databaseSegment.Name, objectSegment.Name)
	if err != nil {
		return model.ObjectMeta{}, err
	}
	indexes, err := listIndexes(ctx, exec, databaseSegment.Name, objectSegment.Name)
	if err != nil {
		return model.ObjectMeta{}, err
	}
	foreignKeys, err := listForeignKeys(ctx, exec, databaseSegment.Name, objectSegment.Name)
	if err != nil {
		return model.ObjectMeta{}, err
	}
	referencedBy, err := listReferencedBy(ctx, exec, databaseSegment.Name, objectSegment.Name)
	if err != nil {
		return model.ObjectMeta{}, err
	}
	primaryKey := adapters.PrimaryKeyFromIndexes(indexes)
	columns := adapters.MarkPrimaryKey(rawColumns, primaryKey)
	adapters.MarkNested(columns, typeClassFor)
	// MariaDB's JSON is longtext plus a json_valid check.
	if a.mariadbServer.Load() {
		if err := markJSONChecked(ctx, exec, databaseSegment.Name, objectSegment.Name, columns); err != nil {
			return model.ObjectMeta{}, err
		}
	}

	var tableRows *int64
	var comment *string
	var kind string
	err = exec(ctx, `SELECT TABLE_TYPE AS table_type, TABLE_ROWS AS table_rows, TABLE_COMMENT AS comment
	 FROM information_schema.TABLES WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?`,
		[]any{databaseSegment.Name, objectSegment.Name}, func(rows *sql.Rows) error {
			var tableType string
			if err := rows.Scan(&tableType, &tableRows, &comment); err != nil {
				return err
			}
			kind = nodeKindFor(tableType)
			return nil
		})
	if err != nil {
		return model.ObjectMeta{}, err
	}
	if kind == "" {
		return model.ObjectMeta{}, adapters.New(adapters.CodeNotFound, "relation \""+databaseSegment.Name+"\".\""+objectSegment.Name+"\" not found", nil)
	}
	var rowEstimate *int
	if tableRows != nil {
		n := int(*tableRows)
		rowEstimate = &n
	}
	if comment != nil && *comment == "" {
		comment = nil
	}

	return model.ObjectMeta{
		Path: model.EncodePath(path.Segments), Kind: kind, Name: objectSegment.Name,
		QualifiedName: databaseSegment.Name + "." + objectSegment.Name, Columns: columns,
		PrimaryKey: primaryKey, ForeignKeys: foreignKeys, ReferencedBy: referencedBy,
		Indexes: indexes, RowEstimate: rowEstimate, Comment: comment,
	}, nil
}

// SchemaColumns is Describe's schema-wide sibling: every relation's columns in one round trip.
func (a *Adapter) SchemaColumns(ctx context.Context, path model.NodePath, op *adapters.OpCtx) ([]model.RelationColumns, error) {
	segs, err := adapters.RequirePath(path, "schemaColumns", adapters.Seg("database"))
	if err != nil {
		return nil, err
	}
	databaseSegment := segs[0]
	entry, release, err := a.requireEntry(ctx, databaseSegment.Name)
	if err != nil {
		return nil, err
	}
	defer release()
	exec := execFor(entry, op, a.trackerFor(op.OpID))
	return listSchemaColumns(ctx, exec, databaseSegment.Name)
}

var definitionSupportedKinds = map[string]bool{"table": true, "view": true}

// Definition returns the object's definition.
func (a *Adapter) Definition(ctx context.Context, path model.NodePath, op *adapters.OpCtx) (model.ObjectDefinition, error) {
	// The object segment stays unconstrained as in Describe; definitionSupportedKinds is a narrower
	// filter after.
	segs, err := adapters.RequirePath(path, "definition", adapters.Seg("database"), adapters.AnySeg("table"))
	if err != nil {
		return model.ObjectDefinition{}, err
	}
	databaseSegment, objectSegment := segs[0], segs[1]
	if !definitionSupportedKinds[objectSegment.Kind] {
		return model.ObjectDefinition{}, adapters.Unsupported(a.Kind(), "definition for "+objectSegment.Kind)
	}
	entry, release, err := a.requireEntry(ctx, databaseSegment.Name)
	if err != nil {
		return model.ObjectDefinition{}, err
	}
	defer release()
	exec := execFor(entry, op, a.trackerFor(op.OpID))
	return buildDefinition(ctx, exec, path.Segments, databaseSegment.Name, objectSegment.Kind, objectSegment.Name)
}

// Read returns one page of rows.
func (a *Adapter) Read(ctx context.Context, req adapters.ReadRequest, op *adapters.OpCtx) (page.Page, error) {
	// Unlike Describe and Definition, the object segment is kind-checked: Read targets a table or
	// view.
	segs, err := adapters.RequirePath(req.Path, "read", adapters.Seg("database"), adapters.Seg("table", "table", "view"))
	if err != nil {
		return nil, err
	}
	databaseSegment, objectSegment := segs[0], segs[1]
	entry, release, err := a.requireEntry(ctx, databaseSegment.Name)
	if err != nil {
		return nil, err
	}
	defer release()
	target, err := getReadTarget(ctx, execFor(entry, op, a.trackerFor(op.OpID)), databaseSegment.Name, objectSegment.Name)
	if err != nil {
		return nil, err
	}
	if req.StatementTimeout > 0 {
		restore, err := setSessionTimeout(ctx, entry, req.StatementTimeout, a.mariadbServer.Load())
		if err != nil {
			return nil, err
		}
		defer restore()
	}
	result, err := readPage(ctx, entry, op, a.trackerFor(op.OpID), target, readReq{
		Projection: req.Projection, Filter: req.Filter, Sort: req.Sort, PageSize: req.PageSize, Cursor: req.Cursor,
		Conditions:      req.Conditions,
		NoImplicitOrder: req.NoImplicitOrder,
	})
	if err != nil {
		return nil, timeoutError(ctx, req.StatementTimeout, err)
	}
	return result, nil
}

// Count returns a row count.
func (a *Adapter) Count(ctx context.Context, req adapters.CountRequest, op *adapters.OpCtx) (adapters.CountResult, error) {
	segs, err := adapters.RequirePath(req.Path, "count", adapters.Seg("database"), adapters.Seg("table", "table", "view"))
	if err != nil {
		return adapters.CountResult{}, err
	}
	databaseSegment, objectSegment := segs[0], segs[1]
	entry, release, err := a.requireEntry(ctx, databaseSegment.Name)
	if err != nil {
		return adapters.CountResult{}, err
	}
	defer release()
	track := a.trackerFor(op.OpID)
	target := QualifiedName{Database: databaseSegment.Name, Table: objectSegment.Name}
	var columns []model.ColumnMeta
	if len(req.Conditions) > 0 {
		// Conditions need column metadata (types, binary detection), unlike a bare count.
		rt, err := getReadTarget(ctx, execFor(entry, op, track), databaseSegment.Name, objectSegment.Name)
		if err != nil {
			return adapters.CountResult{}, err
		}
		columns = rt.Columns
	}
	if req.StatementTimeout > 0 {
		restore, err := setSessionTimeout(ctx, entry, req.StatementTimeout, a.mariadbServer.Load())
		if err != nil {
			return adapters.CountResult{}, err
		}
		defer restore()
	}
	res, err := countRows(ctx, entry, op, track, target, req.Filter, req.Conditions, columns)
	if err != nil {
		return adapters.CountResult{}, timeoutError(ctx, req.StatementTimeout, err)
	}
	return res, nil
}

// Preview renders the mutation statements without executing.
func (a *Adapter) Preview(plan model.MutationPlan) ([]string, error) { return preview(plan) }

// Mutate commits the plan in one transaction.
func (a *Adapter) Mutate(ctx context.Context, plan model.MutationPlan, op *adapters.OpCtx) (model.MutationResult, error) {
	if len(plan.Path.Segments) == 0 || plan.Path.Segments[0].Kind != "database" {
		return model.MutationResult{}, adapters.Contract("unexpected root path segment kind", nil)
	}
	entry, release, err := a.requireEntry(ctx, plan.Path.Segments[0].Name)
	if err != nil {
		return model.MutationResult{}, err
	}
	defer release()
	return mutate(ctx, entry, op, a.trackerFor(op.OpID), a.state.Load().ReadOnly, plan)
}

// Execute runs the console batch.
func (a *Adapter) Execute(ctx context.Context, req model.ConsoleRequest, op *adapters.OpCtx) ([]page.Page, error) {
	database := ""
	if len(req.Path.Segments) > 0 && req.Path.Segments[0].Kind == "database" {
		database = req.Path.Segments[0].Name
	}
	entry, release, err := a.requireEntry(ctx, database)
	if err != nil {
		return nil, err
	}
	defer release()
	mariadb := a.mariadbServer.Load()
	// Reported on failure too: a failed statement can leave the transaction open.
	defer reportTransaction(ctx, entry, op, mariadb)
	return execute(ctx, entry, op, a.trackerFor(op.OpID), a.state.Load().ReadOnly || req.ReadOnly, a.state.Load().ReadOnly, req.Statements, req.Params, adapters.ConsoleCapFor(req), req.StatementTimeout, mariadb)
}

// DownloadObject is never reached: Caps.FileTransfer is false.
func (a *Adapter) DownloadObject(ctx context.Context, req model.ObjectDownloadRequest, op *adapters.OpCtx) (model.ObjectTransferResult, error) {
	return model.ObjectTransferResult{}, adapters.Unsupported(a.Kind(), "file transfer")
}

// KeyTypes is unreachable: Caps.KeyTypes is false.
func (a *Adapter) KeyTypes(ctx context.Context, paths []model.NodePath, op *adapters.OpCtx) ([]string, error) {
	return nil, adapters.Unsupported(a.Kind(), "key types")
}

// Cancel kills via a short-lived side connection; killing your own query needs no PROCESS/SUPER
// privilege.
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

	mc, err := BuildConfig(*cfg, "", a.profile, a.deps.Log)
	if err != nil {
		a.deps.Log("warn", a.Kind()+" cancel("+opID+") failed: "+err.Error())
		return false, nil
	}
	connector, err := mysql.NewConnector(mc)
	if err != nil {
		a.deps.Log("warn", a.Kind()+" cancel("+opID+") failed: "+err.Error())
		return false, nil
	}
	side := sql.OpenDB(connector)
	defer side.Close()

	if _, err := side.ExecContext(ctx, "KILL QUERY "+strconv.FormatUint(uint64(running.ThreadID), 10)); err != nil {
		a.deps.Log("warn", a.Kind()+" cancel("+opID+") failed: "+err.Error())
		return false, nil
	}
	return true, nil
}

// trackerFor registers the running query; the identity check stops an earlier statement settling
// late from unregistering a later one.
func (a *Adapter) trackerFor(opID string) TrackQuery {
	return a.tracker.TrackerFor(opID)
}
