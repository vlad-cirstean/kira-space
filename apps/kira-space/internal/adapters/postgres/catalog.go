package postgres

import (
	"context"
	"sync"

	"github.com/jackc/pgx/v5"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// queryExec runs a catalog query, cancellable and command-logged; scan is called per row.
type queryExec func(ctx context.Context, sql string, params []any, scan func(pgx.Rows) error) error

// execFor detaches ctx from the op, so cancel never closes the pinned conn.
func execFor(conn *trackedConn, op *adapters.OpCtx, track TrackQuery) queryExec {
	return func(ctx context.Context, sql string, params []any, scan func(pgx.Rows) error) error {
		op.SetCommand(sql)
		if err := adapters.CheckNotStarted(ctx); err != nil {
			return err
		}
		release := track(conn.running())
		done := conn.track()

		var mu sync.Mutex
		abandoned := false
		_, err := adapters.RunWithAbortRace(ctx, func() { release(); done() }, func(queryCtx context.Context) (struct{}, error) {
			rows, err := conn.Query(queryCtx, sql, params...)
			if err != nil {
				return struct{}{}, mapError(err)
			}
			defer rows.Close()
			for rows.Next() {
				mu.Lock()
				if abandoned {
					mu.Unlock()
					return struct{}{}, adapters.CheckCancelled(ctx)
				}
				err := scan(rows)
				mu.Unlock()
				if err != nil {
					return struct{}{}, mapError(err)
				}
			}
			if err := rows.Err(); err != nil {
				return struct{}{}, mapError(err)
			}
			return struct{}{}, nil
		})
		mu.Lock()
		abandoned = true
		mu.Unlock()
		return err
	}
}

func databasePath(segments ...model.PathSegment) string {
	return model.EncodePath(segments)
}

// listDatabases lists the server's databases as tree nodes.
func listDatabases(ctx context.Context, exec queryExec, currentDatabase string) ([]model.TreeNode, error) {
	var nodes []model.TreeNode
	err := exec(ctx, `SELECT datname AS name,
	        pg_catalog.shobj_description(oid, 'pg_database') AS comment
	 FROM pg_database
	 WHERE NOT datistemplate AND datallowconn
	 ORDER BY datname`, nil, func(rows pgx.Rows) error {
		var name string
		var comment *string
		if err := rows.Scan(&name, &comment); err != nil {
			return err
		}
		var detail *string
		if name == currentDatabase {
			d := "connected"
			detail = &d
		}
		nodes = append(nodes, model.TreeNode{
			Kind: "database", Name: name,
			Path:        databasePath(model.PathSegment{Kind: "database", Name: name}),
			HasChildren: true, Detail: detail,
		})
		return nil
	})
	return nodes, err
}

// listSchemas lists a database's schemas; system schemas are hidden.
func listSchemas(ctx context.Context, exec queryExec, databaseSegment string) ([]model.TreeNode, error) {
	var nodes []model.TreeNode
	err := exec(ctx, `SELECT nspname AS name
	 FROM pg_namespace
	 WHERE nspname NOT IN ('pg_catalog', 'information_schema')
	   AND nspname NOT LIKE 'pg\_toast%' AND nspname NOT LIKE 'pg\_temp%'
	 ORDER BY nspname`, nil, func(rows pgx.Rows) error {
		var name string
		if err := rows.Scan(&name); err != nil {
			return err
		}
		nodes = append(nodes, model.TreeNode{
			Kind: "schema", Name: name,
			Path: databasePath(
				model.PathSegment{Kind: "database", Name: databaseSegment},
				model.PathSegment{Kind: "schema", Name: name},
			),
			HasChildren: true,
		})
		return nil
	})
	return nodes, err
}

var relkindToNodeKind = map[string]string{
	"r": "table", "p": "table", "v": "view", "m": "matview", "S": "sequence",
}

// listRelationsAndFunctions lists a schema's children with no folder nodes; functions share the
// level.
func listRelationsAndFunctions(ctx context.Context, exec queryExec, databaseSegment, schema string) ([]model.TreeNode, error) {
	var nodes []model.TreeNode
	err := exec(ctx, `SELECT c.relname AS name, c.relkind,
	        c.reltuples::bigint AS row_estimate,
	        obj_description(c.oid, 'pg_class') AS comment
	 FROM pg_class c
	 JOIN pg_namespace n ON n.oid = c.relnamespace
	 WHERE n.nspname = $1 AND c.relkind = ANY('{r,p,v,m,S}') AND NOT c.relispartition
	 ORDER BY CASE c.relkind WHEN 'r' THEN 0 WHEN 'p' THEN 0 WHEN 'v' THEN 1
	                         WHEN 'm' THEN 2 WHEN 'S' THEN 3 END, c.relname`,
		[]any{schema}, func(rows pgx.Rows) error {
			var name, relkind string
			var rowEstimate *int64
			var comment *string
			if err := rows.Scan(&name, &relkind, &rowEstimate, &comment); err != nil {
				return err
			}
			kind, ok := relkindToNodeKind[relkind]
			if !ok {
				kind = "table"
			}
			var detail *string
			// Postgres uses -1 for "never analysed" — render nothing, never the raw -1.
			if (kind == "table" || kind == "matview") && rowEstimate != nil && *rowEstimate >= 0 {
				d := "~" + adapters.AbbreviateCount(*rowEstimate)
				detail = &d
			}
			nodes = append(nodes, model.TreeNode{
				Kind: kind, Name: name,
				Path: databasePath(
					model.PathSegment{Kind: "database", Name: databaseSegment},
					model.PathSegment{Kind: "schema", Name: schema},
					model.PathSegment{Kind: kind, Name: name},
				),
				HasChildren: relkind == "p", Detail: detail,
			})
			return nil
		})
	if err != nil {
		return nil, err
	}

	err = exec(ctx, `SELECT p.proname AS name,
	        pg_get_function_identity_arguments(p.oid) AS args
	 FROM pg_proc p
	 JOIN pg_namespace n ON n.oid = p.pronamespace
	 WHERE n.nspname = $1 AND p.prokind IN ('f', 'p')
	 ORDER BY p.proname`, []any{schema}, func(rows pgx.Rows) error {
		var name, args string
		if err := rows.Scan(&name, &args); err != nil {
			return err
		}
		detail := "(" + args + ")"
		nodes = append(nodes, model.TreeNode{
			Kind: "function", Name: name,
			Path: databasePath(
				model.PathSegment{Kind: "database", Name: databaseSegment},
				model.PathSegment{Kind: "schema", Name: schema},
				model.PathSegment{Kind: "function", Name: name},
			),
			HasChildren: false, Detail: &detail,
		})
		return nil
	})
	return nodes, err
}

// listPartitions lists declarative partitions, each with its own schema path; inheritance children
// stay top-level.
func listPartitions(ctx context.Context, exec queryExec, databaseSegment, schema, table string) ([]model.TreeNode, error) {
	nodes := []model.TreeNode{}
	err := exec(ctx, `SELECT c.relname, n.nspname, c.relkind, c.reltuples::bigint
	 FROM pg_inherits i
	 JOIN pg_class c ON c.oid = i.inhrelid
	 JOIN pg_namespace n ON n.oid = c.relnamespace
	 WHERE c.relispartition
	   AND i.inhparent = (SELECT pc.oid FROM pg_class pc
	                        JOIN pg_namespace pn ON pn.oid = pc.relnamespace
	                       WHERE pn.nspname = $1 AND pc.relname = $2)
	 ORDER BY c.relname`, []any{schema, table}, func(rows pgx.Rows) error {
		var name, partSchema, relkind string
		var rowEstimate *int64
		if err := rows.Scan(&name, &partSchema, &relkind, &rowEstimate); err != nil {
			return err
		}
		var detail *string
		if rowEstimate != nil && *rowEstimate >= 0 {
			d := "~" + adapters.AbbreviateCount(*rowEstimate)
			detail = &d
		}
		nodes = append(nodes, model.TreeNode{
			Kind: "table", Name: name,
			Path: databasePath(
				model.PathSegment{Kind: "database", Name: databaseSegment},
				model.PathSegment{Kind: "schema", Name: partSchema},
				model.PathSegment{Kind: "table", Name: name},
			),
			HasChildren: relkind == "p", Detail: detail,
		})
		return nil
	})
	return nodes, err
}

// RelationInfo is a relation's OID, comment and row estimate.
type RelationInfo struct {
	OID         string
	Comment     *string
	RowEstimate *int64
	// Kind is the node kind the tree lists the relation as, empty when it lists none.
	Kind string
}

// getRelationInfo is Describe's OID lookup, also fetching comment and row estimate.
func getRelationInfo(ctx context.Context, exec queryExec, schema, table string) (RelationInfo, error) {
	var info RelationInfo
	found := false
	err := exec(ctx, `SELECT c.oid::text AS oid, obj_description(c.oid, 'pg_class') AS comment,
	        c.reltuples::bigint AS row_estimate, c.relkind, c.relispartition
	 FROM pg_class c
	 JOIN pg_namespace n ON n.oid = c.relnamespace
	 WHERE n.nspname = $1 AND c.relname = $2`, []any{schema, table}, func(rows pgx.Rows) error {
		found = true
		var rowEstimate *int64
		var relkind string
		var partition bool
		if err := rows.Scan(&info.OID, &info.Comment, &rowEstimate, &relkind, &partition); err != nil {
			return err
		}
		info.Kind = relkindToNodeKind[relkind]
		// A foreign partition is listed as a table under its parent; other foreign tables are not.
		if relkind == "f" && partition {
			info.Kind = "table"
		}
		// Postgres uses -1 for "never analysed" — surface nil, never the raw -1.
		if rowEstimate != nil && *rowEstimate >= 0 {
			info.RowEstimate = rowEstimate
		}
		return nil
	})
	if err != nil {
		return RelationInfo{}, err
	}
	if !found {
		return RelationInfo{}, adapters.New(adapters.CodeNotFound, "relation \""+schema+"\".\""+table+"\" not found", nil)
	}
	return info, nil
}

// listColumns returns raw columns, IsPrimaryKey false; callers fold in the key list from
// listIndexes.
func listColumns(ctx context.Context, exec queryExec, schema, table string) ([]model.ColumnMeta, error) {
	var columns []model.ColumnMeta
	err := exec(ctx, `SELECT a.attname AS name, a.attnum AS position,
	        format_type(a.atttypid, a.atttypmod) AS data_type,
	        NOT a.attnotnull AS nullable,
	        pg_get_expr(d.adbin, d.adrelid) AS default_expr,
	        col_description(a.attrelid, a.attnum) AS comment
	 FROM pg_attribute a
	 LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
	 WHERE a.attrelid = (
	         SELECT c.oid FROM pg_class c
	         JOIN pg_namespace n ON n.oid = c.relnamespace
	         WHERE n.nspname = $1 AND c.relname = $2)
	   AND a.attnum > 0 AND NOT a.attisdropped
	 ORDER BY a.attnum`, []any{schema, table}, func(rows pgx.Rows) error {
		var col model.ColumnMeta
		var position int32
		if err := rows.Scan(&col.Name, &position, &col.DataType, &col.Nullable, &col.DefaultExpr, &col.Comment); err != nil {
			return err
		}
		col.Position = int(position)
		columns = append(columns, col)
		return nil
	})
	return columns, err
}

// markNestedTypes flags what a type name cannot show: composite, array, hstore, xml and JSON types,
// each also behind domains.
func markNestedTypes(ctx context.Context, exec queryExec, relOID string, columns []model.ColumnMeta) error {
	nested := map[string]bool{}
	err := exec(ctx, `WITH RECURSIVE base(name, type_oid) AS (
	         SELECT a.attname, a.atttypid FROM pg_attribute a
	          WHERE a.attrelid = $1::oid AND a.attnum > 0 AND NOT a.attisdropped
	         UNION ALL
	         SELECT b.name, t.typbasetype FROM base b JOIN pg_type t ON t.oid = b.type_oid
	          WHERE t.typtype = 'd')
	 SELECT b.name FROM base b JOIN pg_type t ON t.oid = b.type_oid
	  WHERE t.typtype = 'c' OR t.typcategory = 'A' OR t.typname IN ('json', 'jsonb', 'hstore', 'xml')`,
		[]any{relOID}, func(rows pgx.Rows) error {
			var name string
			if err := rows.Scan(&name); err != nil {
				return err
			}
			nested[name] = true
			return nil
		})
	if err != nil {
		return err
	}
	for i := range columns {
		if nested[columns[i].Name] {
			columns[i].Nested = true
		}
	}
	return nil
}

// listSchemaColumns widens listColumns schema-wide; one LEFT JOIN on pg_index gives IsPrimaryKey
// cheaply.
func listSchemaColumns(ctx context.Context, exec queryExec, schema string) ([]model.RelationColumns, error) {
	byName := map[string]*model.RelationColumns{}
	var order []string
	err := exec(ctx, `SELECT c.relname AS table_name, c.relkind,
	        a.attname AS name, a.attnum AS position,
	        format_type(a.atttypid, a.atttypmod) AS data_type,
	        NOT a.attnotnull AS nullable,
	        pg_get_expr(d.adbin, d.adrelid) AS default_expr,
	        col_description(a.attrelid, a.attnum) AS comment,
	        (ix.indexrelid IS NOT NULL) AS is_primary_key
	 FROM pg_class c
	 JOIN pg_namespace n ON n.oid = c.relnamespace
	 JOIN pg_attribute a ON a.attrelid = c.oid AND a.attnum > 0 AND NOT a.attisdropped
	 LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum
	 LEFT JOIN pg_index ix ON ix.indrelid = c.oid AND ix.indisprimary AND a.attnum = ANY(ix.indkey)
	 WHERE n.nspname = $1 AND c.relkind = ANY('{r,p,v,m}')
	 ORDER BY c.relname, a.attnum`, []any{schema}, func(rows pgx.Rows) error {
		var tableName, relkind string
		var col model.ColumnMeta
		var position int32
		if err := rows.Scan(&tableName, &relkind, &col.Name, &position, &col.DataType, &col.Nullable,
			&col.DefaultExpr, &col.Comment, &col.IsPrimaryKey); err != nil {
			return err
		}
		col.Position = int(position)
		rc, ok := byName[tableName]
		if !ok {
			kind, ok2 := relkindToNodeKind[relkind]
			if !ok2 {
				kind = "table"
			}
			rc = &model.RelationColumns{Name: tableName, Kind: kind, Columns: []model.ColumnMeta{}}
			byName[tableName] = rc
			order = append(order, tableName)
		}
		rc.Columns = append(rc.Columns, col)
		return nil
	})
	if err != nil {
		return nil, err
	}
	out := make([]model.RelationColumns, len(order))
	for i, name := range order {
		out[i] = *byName[name]
	}
	return out, nil
}

// listIndexes lists a relation's indexes.
func listIndexes(ctx context.Context, exec queryExec, relOID string) ([]model.IndexMeta, error) {
	var indexes []model.IndexMeta
	err := exec(ctx, `SELECT i.relname AS name, ix.indisunique AS unique, ix.indisprimary AS primary, ix.indpred IS NOT NULL AS partial,
	        am.amname AS method,
	        ARRAY(SELECT pg_get_indexdef(ix.indexrelid, k.i + 1, true)
	              FROM generate_subscripts(ix.indkey, 1) AS k(i) ORDER BY k.i) AS columns
	 FROM pg_index ix
	 JOIN pg_class i ON i.oid = ix.indexrelid
	 JOIN pg_am am ON am.oid = i.relam
	 WHERE ix.indrelid = $1::oid`, []any{relOID}, func(rows pgx.Rows) error {
		var idx model.IndexMeta
		if err := rows.Scan(&idx.Name, &idx.Unique, &idx.Primary, &idx.Partial, &idx.Method, &idx.Columns); err != nil {
			return err
		}
		indexes = append(indexes, idx)
		return nil
	})
	return indexes, err
}

// ReadTarget is the read path's view of a relation.
type ReadTarget struct {
	OID           string
	QualifiedName QualifiedName
	Columns       []model.ColumnMeta
	// PrimaryKey is nil when the relation has none.
	PrimaryKey []string
	// UniqueKeys are unique indexes whose columns are all NOT NULL: keyset tiebreaker candidates.
	UniqueKeys [][]string
}

// QualifiedName is the schema/relation pair SQL here quotes and joins itself, never interpolated
// raw.
type QualifiedName struct {
	Schema, Relation string
}

// getReadTarget resolves the relation shape fresh on each uncached read.
func getReadTarget(ctx context.Context, exec queryExec, schema, relation string) (ReadTarget, error) {
	info, err := getRelationInfo(ctx, exec, schema, relation)
	if err != nil {
		return ReadTarget{}, err
	}
	rawColumns, err := listColumns(ctx, exec, schema, relation)
	if err != nil {
		return ReadTarget{}, err
	}
	indexes, err := listIndexes(ctx, exec, info.OID)
	if err != nil {
		return ReadTarget{}, err
	}
	shape := adapters.ResolveKeyShape(rawColumns, indexes)
	return ReadTarget{
		OID: info.OID, QualifiedName: QualifiedName{Schema: schema, Relation: relation},
		Columns: shape.Columns, PrimaryKey: shape.PrimaryKey, UniqueKeys: shape.UniqueKeys,
	}, nil
}

var constraintAction = map[string]string{
	"a": "NO ACTION", "r": "RESTRICT", "c": "CASCADE", "n": "SET NULL", "d": "SET DEFAULT",
}

func mapConstraintAction(code *string) *string {
	if code == nil {
		return nil
	}
	action, ok := constraintAction[*code]
	if !ok {
		return nil
	}
	return &action
}

// foreignKeyEdge pairs the meta with the other table's raw schema/table; ReferencedPath is encoded.
type foreignKeyEdge struct {
	meta                              model.ForeignKeyMeta
	referencedSchema, referencedTable string
}

func queryForeignKeyEdges(ctx context.Context, exec queryExec, relOID, direction string) ([]foreignKeyEdge, error) {
	whereClause := "con.conrelid = $1::oid"
	if direction == "inbound" {
		whereClause = "con.confrelid = $1::oid"
	}
	var edges []foreignKeyEdge
	err := exec(ctx, `SELECT con.conname AS name,
	        con.confdeltype AS on_delete, con.confupdtype AS on_update,
	        (SELECT array_agg(att.attname::text ORDER BY u.ord)
	           FROM unnest(con.conkey) WITH ORDINALITY u(attnum, ord)
	           JOIN pg_attribute att ON att.attrelid = con.conrelid AND att.attnum = u.attnum) AS columns,
	        fn.nspname AS ref_schema, fc.relname AS ref_table,
	        (SELECT array_agg(att.attname::text ORDER BY u.ord)
	           FROM unnest(con.confkey) WITH ORDINALITY u(attnum, ord)
	           JOIN pg_attribute att ON att.attrelid = con.confrelid AND att.attnum = u.attnum) AS ref_columns,
	        sn.nspname AS src_schema, sc.relname AS src_table
	 FROM pg_constraint con
	 JOIN pg_class fc ON fc.oid = con.confrelid JOIN pg_namespace fn ON fn.oid = fc.relnamespace
	 JOIN pg_class sc ON sc.oid = con.conrelid  JOIN pg_namespace sn ON sn.oid = sc.relnamespace
	 WHERE con.contype = 'f' AND `+whereClause,
		[]any{relOID}, func(r pgx.Rows) error {
			var name string
			var onDelete, onUpdate *string
			var columns, refColumns []string
			var refSchema, refTable, srcSchema, srcTable string
			if err := r.Scan(&name, &onDelete, &onUpdate, &columns,
				&refSchema, &refTable, &refColumns, &srcSchema, &srcTable); err != nil {
				return err
			}
			meta := model.ForeignKeyMeta{Name: name, OnDelete: mapConstraintAction(onDelete), OnUpdate: mapConstraintAction(onUpdate)}
			edge := foreignKeyEdge{meta: meta}
			// Outbound: my columns are conkey (I am conrelid); the other table is confrelid.
			if direction == "inbound" {
				edge.meta.Columns = refColumns
				edge.meta.ReferencedColumns = columns
				edge.referencedSchema, edge.referencedTable = srcSchema, srcTable
			} else {
				edge.meta.Columns = columns
				edge.meta.ReferencedColumns = refColumns
				edge.referencedSchema, edge.referencedTable = refSchema, refTable
			}
			edges = append(edges, edge)
			return nil
		})
	return edges, err
}

func edgesToForeignKeys(edges []foreignKeyEdge, databaseSegment string) []model.ForeignKeyMeta {
	metas := make([]model.ForeignKeyMeta, len(edges))
	for i, e := range edges {
		metas[i] = e.meta
		metas[i].ReferencedPath = databasePath(
			model.PathSegment{Kind: "database", Name: databaseSegment},
			model.PathSegment{Kind: "schema", Name: e.referencedSchema},
			model.PathSegment{Kind: "table", Name: e.referencedTable},
		)
	}
	return metas
}

// listForeignKeys lists outbound FKs: conkey columns are this table's; referenced* describe the
// other.
func listForeignKeys(ctx context.Context, exec queryExec, relOID, databaseSegment string) ([]model.ForeignKeyMeta, error) {
	edges, err := queryForeignKeyEdges(ctx, exec, relOID, "outbound")
	if err != nil {
		return nil, err
	}
	return edgesToForeignKeys(edges, databaseSegment), nil
}

// listReferencedBy lists inbound FKs, mirroring listForeignKeys.
func listReferencedBy(ctx context.Context, exec queryExec, relOID, databaseSegment string) ([]model.ForeignKeyMeta, error) {
	edges, err := queryForeignKeyEdges(ctx, exec, relOID, "inbound")
	if err != nil {
		return nil, err
	}
	return edgesToForeignKeys(edges, databaseSegment), nil
}
