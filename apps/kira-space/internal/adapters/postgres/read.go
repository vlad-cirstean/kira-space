package postgres

import (
	"context"
	"regexp"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// quoteIdent mirrors read.ts. The NUL check is unreachable (server identifiers cannot contain NUL) and
// panics: Host.RunOp's recover() turns it into a failed op.
var quoteIdent = adapters.QuoteIdentDouble

var numericTypePrefix = regexp.MustCompile(`^(int2|int4|int8|smallint|integer|bigint|numeric|decimal|real|double precision|float4|float8|money)\b`)
var temporalTypePrefix = regexp.MustCompile(`^(date|time|timetz|timestamp|timestamptz|interval)\b`)

// typeClassFor maps Postgres types. Array types (`_` prefix, `[]` suffix) first, or "integer[]" matches a
// base prefix.
func typeClassFor(dataType string) page.TypeClass {
	base := strings.ToLower(dataType)
	if strings.HasPrefix(base, "_") || strings.HasSuffix(base, "[]") {
		return page.TypeClassOther
	}
	if numericTypePrefix.MatchString(base) {
		return page.TypeClassNumber
	}
	if base == "boolean" || base == "bool" {
		return page.TypeClassBoolean
	}
	if temporalTypePrefix.MatchString(base) {
		return page.TypeClassTemporal
	}
	if base == "json" || base == "jsonb" {
		return page.TypeClassJSON
	}
	if base == "bytea" {
		return page.TypeClassBinary
	}
	return page.TypeClassText
}

// bytea arrives as `\x…` (hex bytea_output); normalised to the app-wide `0x…` binary convention.
func normalizeCellText(value string, typeClass page.TypeClass) string {
	if typeClass == page.TypeClassBinary && strings.HasPrefix(value, `\x`) {
		return "0x" + value[2:]
	}
	return value
}

// readReq is adapter.ts's ReadRequest minus Path — the request shape readPage actually consumes.
type readReq = adapters.ReadReq

// assertReadOnlyFilterSortSafe guards Read/Count before touching a connection: a filter and a text sort are
// raw SQL fragments run on pgx's simple protocol, which runs every statement in the string, with no
// read-only wrap. On read-only connections a second top-level statement is rejected. Non-read-only
// connections are gated by MCP write permission.
func assertReadOnlyFilterSortSafe(readOnly bool, filter *string, sort *model.SortSpec) error {
	if !readOnly {
		return nil
	}
	if filter != nil {
		if err := adapters.AssertNoHiddenStatement(*filter, adapters.PostgresDialect); err != nil {
			return err
		}
	}
	if sort != nil && sort.Kind == "text" {
		if err := adapters.AssertNoHiddenStatement(sort.Text, adapters.PostgresDialect); err != nil {
			return err
		}
	}
	return nil
}

// readPage is read.ts's readPage — the densest function in the package.
func readPage(ctx context.Context, conn *trackedConn, op *adapters.OpCtx, track TrackQuery, target ReadTarget, req readReq) (page.TabularPage, error) {
	plan, err := adapters.PlanRelationalPage(adapters.RelationalPageArgs{
		Columns: target.Columns, Projection: req.Projection,
		PrimaryKey: target.PrimaryKey, UniqueKeys: target.UniqueKeys,
		Sort: req.Sort, CursorMode: req.Cursor.Mode,
		TypeClassFor: typeClassFor,
		// not detected here yet (definition.go's own attgenerated is the only place this adapter
		// currently reads it) — false rather than a guess.
		GeneratedFor: func(string) bool { return false },
		QuoteIdent:   quoteIdent,
		Fingerprint: adapters.RelationalFingerprint[QualifiedName]{
			Path: target.QualifiedName, Projection: req.Projection, Filter: req.Filter,
			Sort: req.Sort, PageSize: req.PageSize, Conditions: req.Conditions,
		},
	})
	if err != nil {
		return page.TabularPage{}, err
	}
	projectedColumns, order, fetch := plan.ProjectedColumns, plan.Order, plan.Fetch
	columns := plan.Columns

	relationSQL := quoteIdent(target.QualifiedName.Schema) + "." + quoteIdent(target.QualifiedName.Relation)
	selectNames := make([]string, len(fetch.Columns))
	for i, c := range fetch.Columns {
		selectNames[i] = quoteIdent(c.Name)
	}
	selectList := strings.Join(selectNames, ", ")

	var params []any
	addParam := func(value any) int {
		params = append(params, value)
		return len(params)
	}

	whereSQL, err := adapters.ApplyConditions(adapters.WhereClause(req.Filter), req.Conditions, target.Columns, quoteIdent, dollarPlaceholder, addParam, typeClassFor)
	if err != nil {
		return page.TabularPage{}, err
	}
	if plan.WantsKeyset {
		whereSQL, err = adapters.BuildKeysetWhereSQL(req, order, plan.Fingerprint, whereSQL, quoteIdent, dollarPlaceholder, addParam, plan.IsBinaryColumn)
		if err != nil {
			return page.TabularPage{}, err
		}
	}

	sql := adapters.BuildPageSQL(relationSQL, selectList, whereSQL, plan.OrderBySQL, req, dollarPlaceholder, addParam)

	// Streamed into the builder: CellAt is only called for the first and last displayed row, so only those
	// fetch rows are kept. "LIMIT pageSize+1" means at most one row past PageSize arrives; the callback
	// declines to push or track it.
	builder := page.NewTabularPageBuilder(columns)
	var collector adapters.KeysetPageCollector
	var firstRow, lastRow []*string
	err = streamArrayQuery(ctx, conn, sql, params, op, track, QueryOptions{TextMode: true, LogParams: true}, func(row []*string) error {
		if !collector.Track(req.PageSize) {
			return nil
		}

		visible := row[:len(projectedColumns)]
		values := make([]*string, len(visible))
		for i, v := range visible {
			// normalizeCellText rewrites only TypeClassBinary (`\x…` to `0x…`); reuse the scanned *string
			// otherwise to save an allocation per cell.
			if v == nil || columns[i].TypeClass != page.TypeClassBinary {
				values[i] = v
				continue
			}
			normalized := normalizeCellText(*v, columns[i].TypeClass)
			values[i] = &normalized
		}
		if err := builder.AppendRow(values); err != nil {
			return err
		}

		if firstRow == nil {
			firstRow = row
		}
		lastRow = row
		return nil
	})
	if err != nil {
		return page.TabularPage{}, err
	}

	return collector.Finish(builder, plan, req, fetch, order,
		func() { firstRow, lastRow = lastRow, firstRow },
		func(row, col int) *string {
			raw := lastRow[col]
			if row == 0 {
				raw = firstRow[col]
			}
			if raw == nil {
				return nil
			}
			// Keyset tokens carry the app-wide 0x<hex> binary spelling, not bytea's \x<hex>.
			normalized := normalizeCellText(*raw, typeClassFor(fetch.Columns[col].DataType))
			return &normalized
		})
}

func dollarPlaceholder(i int) string { return "$" + strconv.Itoa(i) }

// countRows is read.ts's countRows.
func countRows(ctx context.Context, conn *trackedConn, op *adapters.OpCtx, track TrackQuery, target QualifiedName, filter *string, conds []model.Condition, columns []model.ColumnMeta) (adapters.CountResult, error) {
	relationSQL := quoteIdent(target.Schema) + "." + quoteIdent(target.Relation)
	var params []any
	addParam := func(value any) int {
		params = append(params, value)
		return len(params)
	}
	whereSQL, err := adapters.ApplyConditions(adapters.WhereClause(filter), conds, columns, quoteIdent, dollarPlaceholder, addParam, typeClassFor)
	if err != nil {
		return adapters.CountResult{}, err
	}
	sql := adapters.BuildCountSQLWhere(relationSQL, whereSQL)

	rows, err := runArrayQuery(ctx, conn, sql, params, op, track, QueryOptions{TextMode: true, LogParams: true})
	if err != nil {
		return adapters.CountResult{}, err
	}
	var raw any
	if len(rows) > 0 && len(rows[0]) > 0 && rows[0][0] != nil {
		raw = *rows[0][0]
	}
	value, err := adapters.ParseCountValue(raw)
	if err != nil {
		return adapters.CountResult{}, err
	}
	return adapters.CountResult{Value: value, Exact: true}, nil
}
