package sqlite

import (
	"context"
	"database/sql"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// ClassifyStatement satisfies adapters.StatementClassifier (M2) over the shared SQL classifier.
func (a *Adapter) ClassifyStatement(_ context.Context, statement string) (adapters.OpClass, error) {
	return adapters.ClassifySQL(statement, adapters.SQLiteDialect), nil
}

// columnsFor is console.ts's: a column's declared origin type ('INTEGER', 'TEXT', "" for an expression), as
// pragma_table_xinfo; typeClassFor is the read path's. execute() never consults the catalog, so console
// results are read-only.
func columnsFor(names, declTypes []string) []page.ColumnDescriptor {
	columns := make([]page.ColumnDescriptor, len(names))
	for i, name := range names {
		columns[i] = page.ColumnDescriptor{
			Name: name, DataType: declTypes[i], TypeClass: typeClassFor(declTypes[i]),
			Nullable: true, IsPrimaryKey: false, Generated: false,
		}
	}
	return columns
}

// runOneStatement tells a non-row-returning statement (INSERT/UPDATE/DELETE/DDL/pragma) from a SELECT by
// QueryContext's zero-column result, as mysqlfamily's console.go does (verified for modernc.org/sqlite).
func runOneStatement(ctx context.Context, conn *sql.Conn, sqlText string, args []any, limit page.ResultCap) (page.TabularPage, error) {
	if err := assertSingleStatement(sqlText); err != nil {
		return page.TabularPage{}, err
	}
	rows, err := conn.QueryContext(ctx, sqlText, args...)
	if err != nil {
		return page.TabularPage{}, mapError(err)
	}
	defer rows.Close()

	types, err := rows.ColumnTypes()
	if err != nil {
		return page.TabularPage{}, mapError(err)
	}
	if len(types) == 0 {
		// Non-row statements go through QueryContext (zero columns tells them apart); database/sql Rows has
		// no RowsAffected, so this reports a generic "OK", as in mysql-family.
		return adapters.SingleStatusPage("OK", "text"), nil
	}

	names := make([]string, len(types))
	declTypes := make([]string, len(types))
	for i, t := range types {
		names[i] = t.Name()
		declTypes[i] = t.DatabaseTypeName()
	}
	columns := columnsFor(names, declTypes)

	builder := page.NewTabularPageBuilder(columns)
	truncated := false
	for rows.Next() {
		// Next just proved another row exists; stopping here makes truncated mean "more existed".
		if limit.Reached(builder.RowCount(), builder.Bytes()) {
			truncated = true
			break
		}
		vals := make([]any, len(types))
		dest := make([]any, len(types))
		for i := range vals {
			dest[i] = &vals[i]
		}
		if err := rows.Scan(dest...); err != nil {
			return page.TabularPage{}, mapError(err)
		}
		cells := make([]*string, len(vals))
		for i, v := range vals {
			cells[i] = toCellText(v)
		}
		if err := builder.AppendRow(cells); err != nil {
			return page.TabularPage{}, err
		}
	}
	if err := rows.Err(); err != nil {
		return page.TabularPage{}, mapError(err)
	}
	return builder.Finish(page.CappedPosition(builder.RowCount(), truncated)), nil
}

// execute is console.ts's own execute.
func execute(ctx context.Context, conn *sql.Conn, op *adapters.OpCtx, statements []string, params []model.BindParam, limit page.ResultCap) ([]page.Page, error) {
	if len(statements) == 0 {
		return nil, adapters.T(adapters.CodeQuery, "backend.studio.adapter.noStatements.body", nil, nil)
	}
	args, err := boundArgs(params)
	if err != nil {
		return nil, err
	}
	// One op-log row for the whole batch (P5 precedent), not one per statement.
	op.SetCommand(adapters.CommandWithParams(adapters.JoinConsoleStatements(statements, "--"), params, adapters.ParamQuestion))

	pages := make([]page.Page, len(statements))
	for i, stmt := range statements {
		if err := adapters.CheckCancelled(ctx); err != nil {
			return nil, adapters.AtStatement(err, i)
		}
		p, err := runOneStatement(ctx, conn, stmt, args, limit)
		if err != nil {
			return nil, adapters.AtStatement(err, i)
		}
		pages[i] = p
		limit = adapters.RemainingCap(limit, p.Size())
	}
	return pages, nil
}

// reportTransaction records the session's transaction state on op. modernc.org/sqlite lacks
// sqlite3_get_autocommit, so it probes: BEGIN fails with "cannot start a transaction within a transaction"
// when one is open, and a successful BEGIN is rolled back at once. The probe has its own deadline, so a
// cancelled batch still reports.
func reportTransaction(ctx context.Context, conn *sql.Conn, op *adapters.OpCtx) {
	probeCtx, cancel := context.WithTimeout(context.WithoutCancel(ctx), 5*time.Second)
	defer cancel()
	if _, err := conn.ExecContext(probeCtx, "BEGIN"); err != nil {
		if strings.Contains(err.Error(), "within a transaction") {
			op.SetTransaction(adapters.TxOpen)
		}
		return
	}
	if _, err := conn.ExecContext(probeCtx, "ROLLBACK"); err != nil {
		return
	}
	op.SetTransaction(adapters.TxIdle)
}

// RedactStatement satisfies adapters.StatementRedactor: string literals masked, comments dropped.
func (a *Adapter) RedactStatement(statement string) (string, bool) {
	return adapters.MaskSQLLiterals(statement, adapters.SQLiteDialect)
}

// boundArgs turns bound values into driver arguments: modernc binds them natively.
func boundArgs(params []model.BindParam) ([]any, error) {
	if len(params) == 0 {
		return nil, nil
	}
	vals, err := adapters.DecodeBinds(params)
	if err != nil {
		return nil, err
	}
	out := make([]any, len(vals))
	for i, v := range vals {
		switch v.Kind {
		case adapters.ParamNull:
			out[i] = nil
		case adapters.ParamBool:
			out[i] = int64(0)
			if v.Bool {
				out[i] = int64(1)
			}
		case adapters.ParamInt:
			out[i] = v.Int
		case adapters.ParamList:
			out[i] = v.JSON
		default:
			out[i] = v.Text
		}
	}
	return out, nil
}
