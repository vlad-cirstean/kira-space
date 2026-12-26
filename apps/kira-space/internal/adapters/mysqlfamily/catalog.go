package mysqlfamily

import (
	"context"
	"database/sql"
	"slices"
	"strings"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// queryExec runs a catalog query, cancellable and command-logged; scan is called per row.
type queryExec func(ctx context.Context, query string, params []any, scan func(*sql.Rows) error) error

// execFor detaches ctx from the op, so cancel never closes the pinned conn.
func execFor(conn Entry, op *adapters.OpCtx, track TrackQuery) queryExec {
	return func(ctx context.Context, query string, params []any, scan func(*sql.Rows) error) error {
		op.SetCommand(query)
		if err := adapters.CheckNotStarted(ctx); err != nil {
			return err
		}
		release := track(conn.running())
		done := conn.track()

		var mu sync.Mutex
		abandoned := false
		_, err := adapters.RunWithAbortRace(ctx, func() { release(); done() }, func(queryCtx context.Context) (struct{}, error) {
			rows, err := conn.QueryContext(queryCtx, query, params...)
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

var systemSchemas = []string{"information_schema", "performance_schema", "mysql", "sys"}

// listDatabases lists the server's databases as tree nodes.
func listDatabases(ctx context.Context, exec queryExec, currentDatabase string) ([]model.TreeNode, error) {
	params := make([]any, len(systemSchemas))
	placeholders := ""
	for i, s := range systemSchemas {
		params[i] = s
		if i > 0 {
			placeholders += ", "
		}
		placeholders += "?"
	}
	var nodes []model.TreeNode
	err := exec(ctx, `SELECT SCHEMA_NAME AS name FROM information_schema.SCHEMATA
	 WHERE SCHEMA_NAME NOT IN (`+placeholders+`)
	 ORDER BY SCHEMA_NAME`, params, func(rows *sql.Rows) error {
		var name string
		if err := rows.Scan(&name); err != nil {
			return err
		}
		var detail *string
		if name == currentDatabase {
			d := "connected"
			detail = &d
		}
		nodes = append(nodes, model.TreeNode{
			Kind: "database", Name: name,
			Path:        model.EncodePath([]model.PathSegment{{Kind: "database", Name: name}}),
			HasChildren: true, Detail: detail,
		})
		return nil
	})
	return nodes, err
}

var tableTypeToNodeKind = map[string]string{"BASE TABLE": "table", "VIEW": "view", "SEQUENCE": "sequence"}

// nodeKindFor reads any other TABLE_TYPE as a table.
func nodeKindFor(tableType string) string {
	if kind, ok := tableTypeToNodeKind[tableType]; ok {
		return kind
	}
	return "table"
}

// listTablesAndRoutines lists a database's tables, views and routines; there is no schema level.
func listTablesAndRoutines(ctx context.Context, exec queryExec, database string) ([]model.TreeNode, error) {
	var nodes []model.TreeNode
	err := exec(ctx, `SELECT TABLE_NAME AS name, TABLE_TYPE AS table_type, TABLE_ROWS AS table_rows,
	        TABLE_COMMENT AS comment
	 FROM information_schema.TABLES
	 WHERE TABLE_SCHEMA = ?
	 ORDER BY CASE TABLE_TYPE WHEN 'BASE TABLE' THEN 0 WHEN 'VIEW' THEN 1 WHEN 'SEQUENCE' THEN 2
	                          ELSE 0 END, TABLE_NAME`, []any{database}, func(rows *sql.Rows) error {
		var name, tableType string
		var tableRows *int64
		var comment *string
		if err := rows.Scan(&name, &tableType, &tableRows, &comment); err != nil {
			return err
		}
		kind := nodeKindFor(tableType)
		var detail *string
		if kind == "table" && tableRows != nil {
			d := "~" + adapters.AbbreviateCount(*tableRows)
			detail = &d
		}
		nodes = append(nodes, model.TreeNode{
			Kind: kind, Name: name,
			Path: model.EncodePath([]model.PathSegment{
				{Kind: "database", Name: database}, {Kind: kind, Name: name},
			}),
			HasChildren: false, Detail: detail,
		})
		return nil
	})
	if err != nil {
		return nil, err
	}

	err = exec(ctx, `SELECT ROUTINE_NAME AS name, ROUTINE_TYPE AS routine_type, DTD_IDENTIFIER AS dtd
	 FROM information_schema.ROUTINES
	 WHERE ROUTINE_SCHEMA = ?
	 ORDER BY ROUTINE_NAME`, []any{database}, func(rows *sql.Rows) error {
		var name, routineType string
		var dtd *string
		if err := rows.Scan(&name, &routineType, &dtd); err != nil {
			return err
		}
		var detail *string
		if routineType == "FUNCTION" {
			detail = dtd
		} else {
			d := "procedure"
			detail = &d
		}
		nodes = append(nodes, model.TreeNode{
			Kind: "function", Name: name,
			Path: model.EncodePath([]model.PathSegment{
				{Kind: "database", Name: database}, {Kind: "function", Name: name},
			}),
			HasChildren: false, Detail: detail,
		})
		return nil
	})
	return nodes, err
}

// listColumns uses COLUMN_TYPE, not DATA_TYPE: "varchar(50)" is what the user wants to see.
func listColumns(ctx context.Context, exec queryExec, database, table string) ([]model.ColumnMeta, error) {
	var columns []model.ColumnMeta
	err := exec(ctx, `SELECT COLUMN_NAME AS name, ORDINAL_POSITION AS position, COLUMN_TYPE AS data_type,
	        IS_NULLABLE AS is_nullable, COLUMN_DEFAULT AS default_expr, COLUMN_COMMENT AS comment
	 FROM information_schema.COLUMNS
	 WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?
	 ORDER BY ORDINAL_POSITION`, []any{database, table}, func(rows *sql.Rows) error {
		var col model.ColumnMeta
		var position int64
		var isNullable string
		var comment *string
		if err := rows.Scan(&col.Name, &position, &col.DataType, &isNullable, &col.DefaultExpr, &comment); err != nil {
			return err
		}
		col.Position = int(position)
		col.Nullable = isNullable == "YES"
		if comment != nil && *comment != "" {
			col.Comment = comment
		}
		columns = append(columns, col)
		return nil
	})
	return columns, err
}

// markJSONChecked flags columns a MariaDB CHECK declares to hold JSON.
func markJSONChecked(ctx context.Context, exec queryExec, database, table string, columns []model.ColumnMeta) error {
	var clauses []string
	err := exec(ctx, `SELECT CHECK_CLAUSE FROM information_schema.CHECK_CONSTRAINTS
	 WHERE CONSTRAINT_SCHEMA = ? AND TABLE_NAME = ?`, []any{database, table}, func(rows *sql.Rows) error {
		var clause string
		if err := rows.Scan(&clause); err != nil {
			return err
		}
		clauses = append(clauses, strings.ToLower(clause))
		return nil
	})
	if err != nil {
		return err
	}
	for i, c := range columns {
		call := "json_valid(" + strings.ToLower(quoteIdent(c.Name)) + ")"
		if slices.ContainsFunc(clauses, func(clause string) bool { return strings.Contains(clause, call) }) {
			columns[i].Nested = true
		}
	}
	return nil
}

// listSchemaColumns widens listColumns schema-wide; COLUMN_KEY fills IsPrimaryKey without a
// per-relation query.
func listSchemaColumns(ctx context.Context, exec queryExec, database string) ([]model.RelationColumns, error) {
	byName := map[string]*model.RelationColumns{}
	var order []string
	err := exec(ctx, `SELECT t.TABLE_NAME AS table_name, t.TABLE_TYPE AS table_type,
	        c.COLUMN_NAME AS name, c.ORDINAL_POSITION AS position, c.COLUMN_TYPE AS data_type,
	        c.IS_NULLABLE AS is_nullable, c.COLUMN_DEFAULT AS default_expr, c.COLUMN_COMMENT AS comment,
	        c.COLUMN_KEY AS column_key
	 FROM information_schema.TABLES t
	 JOIN information_schema.COLUMNS c ON c.TABLE_SCHEMA = t.TABLE_SCHEMA AND c.TABLE_NAME = t.TABLE_NAME
	 WHERE t.TABLE_SCHEMA = ?
	 ORDER BY t.TABLE_NAME, c.ORDINAL_POSITION`, []any{database}, func(rows *sql.Rows) error {
		var tableName, tableType, isNullable, columnKey string
		var col model.ColumnMeta
		var position int64
		var comment *string
		if err := rows.Scan(&tableName, &tableType, &col.Name, &position, &col.DataType,
			&isNullable, &col.DefaultExpr, &comment, &columnKey); err != nil {
			return err
		}
		col.Position = int(position)
		col.Nullable = isNullable == "YES"
		if comment != nil && *comment != "" {
			col.Comment = comment
		}
		col.IsPrimaryKey = columnKey == "PRI"
		rc, ok := byName[tableName]
		if !ok {
			kind, ok2 := tableTypeToNodeKind[tableType]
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

// listIndexes lists a table's indexes.
func listIndexes(ctx context.Context, exec queryExec, database, table string) ([]model.IndexMeta, error) {
	type row struct {
		indexName, indexType, columnName string
		nonUnique                        int
	}
	var rowsOut []row
	err := exec(ctx, `SELECT INDEX_NAME AS index_name, NON_UNIQUE AS non_unique, INDEX_TYPE AS index_type,
	        COLUMN_NAME AS column_name, SEQ_IN_INDEX AS seq
	 FROM information_schema.STATISTICS
	 WHERE TABLE_SCHEMA = ? AND TABLE_NAME = ?
	 ORDER BY INDEX_NAME, SEQ_IN_INDEX`, []any{database, table}, func(rows *sql.Rows) error {
		var r row
		var seq int
		if err := rows.Scan(&r.indexName, &r.nonUnique, &r.indexType, &r.columnName, &seq); err != nil {
			return err
		}
		rowsOut = append(rowsOut, r)
		return nil
	})
	if err != nil {
		return nil, err
	}
	order := []string{}
	byName := map[string][]row{}
	for _, r := range rowsOut {
		if _, ok := byName[r.indexName]; !ok {
			order = append(order, r.indexName)
		}
		byName[r.indexName] = append(byName[r.indexName], r)
	}
	indexes := make([]model.IndexMeta, 0, len(order))
	for _, name := range order {
		group := byName[name]
		columns := make([]string, len(group))
		for i, r := range group {
			columns[i] = r.columnName
		}
		method := group[0].indexType
		indexes = append(indexes, model.IndexMeta{
			Name: name, Columns: columns, Unique: group[0].nonUnique == 0, Primary: name == "PRIMARY",
			Method: &method,
		})
	}
	return indexes, nil
}

var constraintActionNames = map[string]string{
	"NO ACTION": "NO ACTION", "RESTRICT": "RESTRICT", "CASCADE": "CASCADE",
	"SET NULL": "SET NULL", "SET DEFAULT": "SET DEFAULT",
}

// listForeignKeys lists outbound FKs; referencedPath is database/table, one segment shallower than
// Postgres's.
func listForeignKeys(ctx context.Context, exec queryExec, database, table string) ([]model.ForeignKeyMeta, error) {
	return queryForeignKeys(ctx, exec, `SELECT kcu.CONSTRAINT_NAME AS name, kcu.COLUMN_NAME AS column_name,
	        kcu.REFERENCED_TABLE_SCHEMA AS ref_schema, kcu.REFERENCED_TABLE_NAME AS ref_table,
	        kcu.REFERENCED_COLUMN_NAME AS ref_column,
	        rc.DELETE_RULE AS on_delete, rc.UPDATE_RULE AS on_update
	 FROM information_schema.KEY_COLUMN_USAGE kcu
	 JOIN information_schema.REFERENTIAL_CONSTRAINTS rc
	   ON rc.CONSTRAINT_SCHEMA = kcu.CONSTRAINT_SCHEMA AND rc.CONSTRAINT_NAME = kcu.CONSTRAINT_NAME
	 WHERE kcu.TABLE_SCHEMA = ? AND kcu.TABLE_NAME = ? AND kcu.REFERENCED_TABLE_NAME IS NOT NULL
	 ORDER BY kcu.CONSTRAINT_NAME, kcu.ORDINAL_POSITION`, []any{database, table},
		func(r fkScanRow) (name, col, refDB, refTable, refCol, onDel, onUpd string) {
			return r.Name, r.Col2, r.Col3, r.Col4, r.Col5, r.OnDelete, r.OnUpdate
		})
}

// listReferencedBy lists inbound FKs: this table is ref_column, the referencing table src_*.
func listReferencedBy(ctx context.Context, exec queryExec, database, table string) ([]model.ForeignKeyMeta, error) {
	return queryForeignKeys(ctx, exec, `SELECT kcu.CONSTRAINT_NAME AS name, kcu.TABLE_SCHEMA AS src_schema, kcu.TABLE_NAME AS src_table,
	        kcu.COLUMN_NAME AS src_column, kcu.REFERENCED_COLUMN_NAME AS ref_column,
	        rc.DELETE_RULE AS on_delete, rc.UPDATE_RULE AS on_update
	 FROM information_schema.KEY_COLUMN_USAGE kcu
	 JOIN information_schema.REFERENTIAL_CONSTRAINTS rc
	   ON rc.CONSTRAINT_SCHEMA = kcu.CONSTRAINT_SCHEMA AND rc.CONSTRAINT_NAME = kcu.CONSTRAINT_NAME
	 WHERE kcu.REFERENCED_TABLE_SCHEMA = ? AND kcu.REFERENCED_TABLE_NAME = ?
	 ORDER BY kcu.CONSTRAINT_NAME, kcu.ORDINAL_POSITION`, []any{database, table},
		func(r fkScanRow) (name, col, refDB, refTable, refCol, onDel, onUpd string) {
			return r.Name, r.Col5, r.Col2, r.Col3, r.Col4, r.OnDelete, r.OnUpdate
		})
}

// fkScanRow scans queryForeignKeys' rows: five role-varying columns, each call's SELECT says which,
// plus two named.
type fkScanRow struct {
	Name                   string
	Col2, Col3, Col4, Col5 string
	OnDelete, OnUpdate     string
}

// queryForeignKeys is the shared FK query/scan/group; only WHERE and column roles differ.
func queryForeignKeys(ctx context.Context, exec queryExec, query string, params []any, get func(fkScanRow) (name, col, refDatabase, refTable, refCol, onDelete, onUpdate string)) ([]model.ForeignKeyMeta, error) {
	var rowsOut []fkScanRow
	err := exec(ctx, query, params, func(rows *sql.Rows) error {
		var r fkScanRow
		if err := rows.Scan(&r.Name, &r.Col2, &r.Col3, &r.Col4, &r.Col5, &r.OnDelete, &r.OnUpdate); err != nil {
			return err
		}
		rowsOut = append(rowsOut, r)
		return nil
	})
	if err != nil {
		return nil, err
	}
	return groupForeignKeys(rowsOut, get), nil
}

// groupForeignKeys keys constraints by (refDatabase, refTable, name): names are unique only per
// schema.
func groupForeignKeys[R any](rows []R, get func(R) (name, col, refDatabase, refTable, refCol, onDelete, onUpdate string)) []model.ForeignKeyMeta {
	order := []string{}
	byKey := map[string][]R{}
	nameOf := map[string]string{}
	for _, r := range rows {
		name, _, refDatabase, refTable, _, _, _ := get(r)
		key := refDatabase + "\x00" + refTable + "\x00" + name
		if _, ok := byKey[key]; !ok {
			order = append(order, key)
			nameOf[key] = name
		}
		byKey[key] = append(byKey[key], r)
	}
	metas := make([]model.ForeignKeyMeta, 0, len(order))
	for _, key := range order {
		group := byKey[key]
		columns := make([]string, len(group))
		refColumns := make([]string, len(group))
		var refDatabase, refTable, onDelete, onUpdate string
		for i, r := range group {
			_, col, rd, rt, rc, od, ou := get(r)
			columns[i] = col
			refColumns[i] = rc
			refDatabase, refTable, onDelete, onUpdate = rd, rt, od, ou
		}
		var onDeletePtr, onUpdatePtr *string
		if v, ok := constraintActionNames[onDelete]; ok {
			onDeletePtr = &v
		}
		if v, ok := constraintActionNames[onUpdate]; ok {
			onUpdatePtr = &v
		}
		metas = append(metas, model.ForeignKeyMeta{
			Name: nameOf[key], Columns: columns,
			ReferencedPath: model.EncodePath([]model.PathSegment{
				{Kind: "database", Name: refDatabase}, {Kind: "table", Name: refTable},
			}),
			ReferencedColumns: refColumns, OnDelete: onDeletePtr, OnUpdate: onUpdatePtr,
		})
	}
	return metas
}

// QualifiedName is the database/table pair every SQL statement here quotes and joins itself, never
// interpolated raw.
type QualifiedName struct {
	Database, Table string
}

// ReadTarget is the read path's view of a relation.
type ReadTarget struct {
	QualifiedName QualifiedName
	Columns       []model.ColumnMeta
	PrimaryKey    []string
	UniqueKeys    [][]string
}

// getReadTarget resolves the relation shape fresh on each uncached read.
func getReadTarget(ctx context.Context, exec queryExec, database, table string) (ReadTarget, error) {
	rawColumns, err := listColumns(ctx, exec, database, table)
	if err != nil {
		return ReadTarget{}, err
	}
	indexes, err := listIndexes(ctx, exec, database, table)
	if err != nil {
		return ReadTarget{}, err
	}
	shape := adapters.ResolveKeyShape(rawColumns, indexes)
	return ReadTarget{
		QualifiedName: QualifiedName{Database: database, Table: table},
		Columns:       shape.Columns, PrimaryKey: shape.PrimaryKey, UniqueKeys: shape.UniqueKeys,
	}, nil
}
