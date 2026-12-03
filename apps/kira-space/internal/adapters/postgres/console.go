package postgres

import (
	"context"
	"errors"
	"fmt"
	"strconv"
	"strings"
	"time"

	"github.com/jackc/pgx/v5"
	"github.com/jackc/pgx/v5/pgconn"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// endTransactionTimeout bounds the wrap's cleanup COMMIT, which must run after Stop cancels the op
// ctx, else the next op sees a stale transaction.
const endTransactionTimeout = 5 * time.Second

// ClassifyStatement satisfies adapters.StatementClassifier over the shared SQL classifier.
func (a *Adapter) ClassifyStatement(_ context.Context, statement string) (adapters.OpClass, error) {
	return adapters.ClassifySQL(statement, adapters.PostgresDialect), nil
}

// rawField is one result column's name and type OID.
type rawField struct {
	name        string
	dataTypeOID uint32
}

// rawResult is one statement's raw rows, fields and command tag.
type rawResult struct {
	rows    [][]*string
	fields  []rawField
	command string
	// truncated: the row cap stopped the read with at least one more row available.
	truncated bool
	// bytes is the cell text held, charged against the batch's shared byte budget.
	bytes int
}

// runRaw needs full field metadata (name, type OID); execute() sets op.SetCommand once per batch.
func runRaw(ctx context.Context, conn *trackedConn, sql string, params []any, op *adapters.OpCtx, track TrackQuery, limit page.ResultCap) (rawResult, error) {
	return runRawArgs(ctx, conn, sql, queryArgs(true, params), op, track, limit)
}

// runBound binds the agent's values server-side over the extended protocol, never pgx's client-side
// interpolation.
func runBound(ctx context.Context, conn *trackedConn, sql string, binds []any, op *adapters.OpCtx, track TrackQuery, limit page.ResultCap) (rawResult, error) {
	args := append([]any{pgx.QueryExecModeDescribeExec, pgx.QueryResultFormats{pgx.TextFormatCode}}, binds...)
	return runRawArgs(ctx, conn, sql, args, op, track, limit)
}

// runRawArgs is runRaw over ready query arguments, execution mode included.
func runRawArgs(ctx context.Context, conn *trackedConn, sql string, qargs []any, op *adapters.OpCtx, track TrackQuery, limit page.ResultCap) (rawResult, error) {
	if err := adapters.CheckNotStarted(ctx); err != nil {
		return rawResult{}, err
	}
	release := track(conn.running())
	done := conn.track()

	return adapters.RunWithAbortRace(ctx, func() { release(); done() }, func(queryCtx context.Context) (rawResult, error) {
		rows, err := conn.Query(queryCtx, sql, qargs...)
		if err != nil {
			return rawResult{}, mapError(err)
		}
		defer rows.Close()

		descs := rows.FieldDescriptions()
		fields := make([]rawField, len(descs))
		for i, d := range descs {
			fields[i] = rawField{name: d.Name, dataTypeOID: d.DataTypeOID}
		}

		var out [][]*string
		held := 0
		truncated := false
		for rows.Next() {
			// Next just proved another row exists, so stopping here makes truncated mean "more
			// existed".
			if limit.Reached(len(out), held) {
				truncated = true
				break
			}
			dest := make([]any, len(descs))
			cells := make([]*string, len(descs))
			for i := range cells {
				dest[i] = &cells[i]
			}
			if err := rows.Scan(dest...); err != nil {
				return rawResult{}, mapError(err)
			}
			// held mirrors what the page builder will keep.
			for i, c := range cells {
				if c == nil {
					continue
				}
				if len(*c) > page.MaxCellBytes {
					clipped := strings.Clone((*c)[:page.MaxCellBytes+1])
					cells[i] = &clipped
					held += page.MaxCellBytes
				} else {
					held += len(*c)
				}
			}
			out = append(out, cells)
		}
		// Close first: it drains what the cap left on the wire.
		rows.Close()
		if err := rows.Err(); err != nil {
			return rawResult{}, mapError(err)
		}

		// pgconn's CommandTag ("INSERT 0 3") is the server's command-complete tag, the status cell
		// for statements without columns.
		return rawResult{rows: out, fields: fields, command: rows.CommandTag().String(), truncated: truncated, bytes: held}, nil
	})
}

// pgTypeMeta is the per-OID type name plus pg_type composite flag (typtype = 'c'), which
// typeClassFor cannot guess from the name.
type pgTypeMeta struct {
	name      string
	composite bool
}

// buildPage turns a rawResult into a TabularPage, resolving type classes through typeMeta.
func buildPage(result rawResult, typeMeta map[uint32]pgTypeMeta) page.TabularPage {
	if len(result.fields) == 0 {
		command := result.command
		if command == "" {
			command = "OK"
		}
		return adapters.SingleStatusPage(command, "text")
	}

	columns := make([]page.ColumnDescriptor, len(result.fields))
	for i, f := range result.fields {
		meta := typeMeta[f.dataTypeOID]
		dataType := meta.name
		if dataType == "" {
			dataType = "unknown"
		}
		typeClass := typeClassFor(dataType)
		if meta.composite {
			// Overrides typeClassFor: dbmcp/render.go's masking gate refuses TypeClassOther tabular
			// columns, which catches composite (whole-row) values.
			typeClass = page.TypeClassOther
		}
		columns[i] = page.ColumnDescriptor{
			Name: f.name, DataType: dataType, TypeClass: typeClass,
			// execute() never consults the catalog, so nullability and PK-ness are unknowable:
			// console results are always read-only.
			Nullable: true, IsPrimaryKey: false, Generated: false,
		}
	}

	builder := page.NewTabularPageBuilder(columns)
	for _, row := range result.rows {
		values := make([]*string, len(row))
		for i, v := range row {
			// normalizeCellText only rewrites TypeClassBinary; otherwise reuse the scanned *string
			// to skip an allocation per cell.
			if v == nil || columns[i].TypeClass != page.TypeClassBinary {
				values[i] = v
				continue
			}
			normalized := normalizeCellText(*v, columns[i].TypeClass)
			values[i] = &normalized
		}
		_ = builder.AppendRow(values)
	}
	return builder.Finish(page.CappedPosition(len(result.rows), result.truncated))
}

func lookupTypeNames(ctx context.Context, conn *trackedConn, op *adapters.OpCtx, track TrackQuery, oids []uint32) (map[uint32]pgTypeMeta, error) {
	result, err := runRaw(ctx, conn, "SELECT oid, typname, typtype FROM pg_type WHERE oid = ANY($1::oid[])", []any{oids}, op, track, page.ResultCap{})
	if err != nil {
		return nil, err
	}
	out := make(map[uint32]pgTypeMeta, len(result.rows))
	for _, row := range result.rows {
		if len(row) < 3 || row[0] == nil || row[1] == nil || row[2] == nil {
			continue
		}
		oid, err := parseUint32(*row[0])
		if err != nil {
			continue
		}
		out[oid] = pgTypeMeta{name: *row[1], composite: *row[2] == "c"}
	}
	return out, nil
}

func parseUint32(s string) (uint32, error) {
	n := 0
	for _, c := range s {
		if c < '0' || c > '9' {
			return 0, adapters.New(adapters.CodeQuery, "not a number: "+s, nil)
		}
		n = n*10 + int(c-'0')
	}
	return uint32(n), nil
}

// verifyReadOnlyWrap re-checks server state after each statement, which text screening can miss:
// still in a read-only transaction, else roll back and re-assert.
func verifyReadOnlyWrap(ctx context.Context, conn *trackedConn, op *adapters.OpCtx, track TrackQuery, connReadOnly bool) error {
	if conn.PgConn().TxStatus() == 'T' {
		res, err := runRaw(ctx, conn, "SELECT current_setting('transaction_read_only'), current_setting('default_transaction_read_only')", nil, op, track, page.ResultCap{})
		if err != nil {
			return err
		}
		if len(res.rows) == 1 && len(res.rows[0]) == 2 && res.rows[0][0] != nil && *res.rows[0][0] == "on" && (!connReadOnly || res.rows[0][1] != nil && *res.rows[0][1] == "on") {
			return nil
		}
	}
	conn.waitInFlight()
	cleanupCtx, cancel := context.WithTimeout(context.WithoutCancel(ctx), endTransactionTimeout)
	defer cancel()
	_, _ = conn.Exec(cleanupCtx, "ROLLBACK")
	if connReadOnly {
		if _, err := conn.Exec(cleanupCtx, "SET default_transaction_read_only = on"); err != nil {
			return mapError(err)
		}
	}
	return adapters.ReadOnlyViolation(connReadOnly)
}

// readOnly: the connect-time default governs only unstarted transactions, so BEGIN READ ONLY wraps
// the batch; AssertNoTransactionEscalation rejects the statement that escapes it.
func execute(ctx context.Context, conn *trackedConn, op *adapters.OpCtx, track TrackQuery, readOnly, connReadOnly bool, statements []string, params []model.BindParam, limit page.ResultCap, timeout time.Duration) (pages []page.Page, err error) {
	defer func() { err = timeoutError(ctx, timeout, err) }()
	binds, err := boundArgs(params)
	if err != nil {
		return nil, err
	}
	if err := checkExecutable(conn, readOnly, connReadOnly, statements); err != nil {
		return nil, err
	}
	op.SetCommand(adapters.CommandWithParams(adapters.JoinConsoleStatements(statements, "--"), params, adapters.ParamDollar))

	end, err := beginBatch(ctx, conn, op, track, readOnly, timeout)
	if err != nil {
		return nil, err
	}
	defer end()

	results := make([]rawResult, 0, len(statements))
	for i, sql := range statements {
		if err := adapters.CheckCancelled(ctx); err != nil {
			return nil, adapters.AtStatement(err, i)
		}
		var result rawResult
		var err error
		if len(params) > 0 {
			result, err = runBound(ctx, conn, sql, binds, op, track, limit)
		} else {
			result, err = runRaw(ctx, conn, sql, nil, op, track, limit)
		}
		if err != nil {
			return nil, adapters.AtStatement(err, i)
		}
		results = append(results, result)
		limit = adapters.RemainingCap(limit, result.bytes)
		if readOnly {
			if err := verifyReadOnlyWrap(ctx, conn, op, track, connReadOnly); err != nil {
				return nil, err
			}
		}
	}

	typeMeta, err := resultTypeMeta(ctx, conn, op, track, results)
	if err != nil {
		return nil, err
	}
	pages = make([]page.Page, len(results))
	for i, r := range results {
		pages[i] = buildPage(r, typeMeta)
	}
	return pages, nil
}

// reportTransaction records the session's transaction state from ReadyForQuery: 'I' idle, 'T' in a
// transaction, 'E' failed.
func reportTransaction(conn *trackedConn, op *adapters.OpCtx) {
	conn.waitInFlight()
	if conn.IsClosed() || conn.PgConn().TxStatus() == 'I' {
		op.SetTransaction(adapters.TxIdle)
		return
	}
	op.SetTransaction(adapters.TxOpen)
}

// checkExecutable runs the pre-flight guards before any statement touches conn.
func checkExecutable(conn *trackedConn, readOnly, connReadOnly bool, statements []string) error {
	if len(statements) == 0 {
		return adapters.T(adapters.CodeQuery, "backend.studio.adapter.noStatements.body", nil, nil)
	}
	if readOnly && connReadOnly {
		if err := adapters.AssertNoTransactionEscalation(statements, adapters.PostgresDialect); err != nil {
			return err
		}
	}
	// A per-request wrap on a writable connection would roll back a user transaction.
	if readOnly && !connReadOnly && conn.PgConn().TxStatus() != 'I' {
		return adapters.OpenTransaction()
	}
	return nil
}

// beginBatch opens the read-only wrap and/or statement timeout; the returned func ends both.
func beginBatch(ctx context.Context, conn *trackedConn, op *adapters.OpCtx, track TrackQuery, readOnly bool, timeout time.Duration) (func(), error) {
	if !readOnly {
		if timeout <= 0 {
			return func() {}, nil
		}
		return setSessionTimeout(ctx, conn, op, track, timeout)
	}
	// COMMIT of an aborted transaction ends with a ROLLBACK tag, not an error.
	cleanup, err := adapters.BeginReadOnlyConsole(ctx, "BEGIN READ ONLY", func(ctx context.Context, sql string) error {
		_, err := conn.Exec(ctx, sql)
		return err
	}, conn.waitInFlight, func(err error) error { return mapError(err) })
	if err != nil {
		return nil, err
	}
	if timeout > 0 {
		// SET LOCAL reverts at the wrap's COMMIT, which runs on every exit: nothing to restore.
		if _, err := conn.Exec(ctx, "SET LOCAL statement_timeout = "+strconv.FormatInt(timeout.Milliseconds(), 10)); err != nil {
			cleanup()
			return nil, mapError(err)
		}
	}
	return cleanup, nil
}

// resultTypeMeta resolves type names for every column OID across results.
func resultTypeMeta(ctx context.Context, conn *trackedConn, op *adapters.OpCtx, track TrackQuery, results []rawResult) (map[uint32]pgTypeMeta, error) {
	oidSet := map[uint32]struct{}{}
	for _, r := range results {
		for _, f := range r.fields {
			oidSet[f.dataTypeOID] = struct{}{}
		}
	}
	if len(oidSet) == 0 {
		return map[uint32]pgTypeMeta{}, nil
	}
	oids := make([]uint32, 0, len(oidSet))
	for o := range oidSet {
		oids = append(oids, o)
	}
	return lookupTypeNames(ctx, conn, op, track, oids)
}

// setSessionTimeout applies the timeout for the batch and returns the restore; the entry lock hides
// the change from other ops.
func setSessionTimeout(ctx context.Context, conn *trackedConn, op *adapters.OpCtx, track TrackQuery, timeout time.Duration) (func(), error) {
	cur, err := runRaw(ctx, conn, "SELECT current_setting('statement_timeout')", nil, op, track, page.ResultCap{})
	if err != nil {
		return nil, err
	}
	if len(cur.rows) != 1 || len(cur.rows[0]) != 1 || cur.rows[0][0] == nil {
		return nil, adapters.Contract("statement_timeout read returned no value", nil)
	}
	saved := *cur.rows[0][0]
	const setSQL = "SELECT set_config('statement_timeout', $1, false)"
	if _, err := runRaw(ctx, conn, setSQL, []any{fmt.Sprintf("%dms", timeout.Milliseconds())}, op, track, page.ResultCap{}); err != nil {
		return nil, err
	}
	return func() {
		conn.waitInFlight()
		if conn.IsClosed() {
			return
		}
		// A failed statement aborts the user transaction: closing would destroy it, and set_config
		// reverts at its rollback.
		if conn.PgConn().TxStatus() == 'E' {
			return
		}
		cleanupCtx, cancel := context.WithTimeout(context.WithoutCancel(ctx), endTransactionTimeout)
		defer cancel()
		if _, err := conn.Exec(cleanupCtx, setSQL, pgx.QueryExecModeSimpleProtocol, saved); err != nil {
			// Never leave a live connection carrying the agent's limit; the pool drops closed ones.
			_ = conn.Close(cleanupCtx)
		}
	}, nil
}

// timeoutError maps the statement_timeout cancel to the typed timeout; Stop and timeout share
// SQLSTATE 57014, but Stop cancels the op ctx first.
func timeoutError(ctx context.Context, timeout time.Duration, err error) error {
	if err == nil || timeout <= 0 || ctx.Err() != nil {
		return err
	}
	var pgErr *pgconn.PgError
	if errors.As(err, &pgErr) && pgErr.Code == "57014" {
		return adapters.CarryDetails(adapters.StatementTimeout(timeout, 0, err), err)
	}
	return err
}

// RedactStatement satisfies adapters.StatementRedactor: string literals masked, comments dropped.
func (a *Adapter) RedactStatement(statement string) (string, bool) {
	return adapters.MaskSQLLiterals(statement, adapters.PostgresDialect)
}

// boundArgs turns bound values into pgx arguments.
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
		out[i] = pgText(v)
	}
	return out, nil
}

func pgText(v adapters.ParamValue) any {
	switch v.Kind {
	case adapters.ParamNull:
		return nil
	case adapters.ParamBool:
		return strconv.FormatBool(v.Bool)
	case adapters.ParamList:
		return pgArrayLiteral(v)
	}
	return v.Text
}

// pgArrayLiteral double-quotes each item, escaping backslash and quote; the server parses it as the
// placeholder's array type.
func pgArrayLiteral(v adapters.ParamValue) string {
	var b strings.Builder
	b.WriteByte('{')
	for i, it := range v.Items {
		if i > 0 {
			b.WriteByte(',')
		}
		text := it.Text
		if it.Kind == adapters.ParamBool {
			text = strconv.FormatBool(it.Bool)
		}
		b.WriteByte('"')
		b.WriteString(strings.NewReplacer(`\`, `\\`, `"`, `\"`).Replace(text))
		b.WriteByte('"')
	}
	b.WriteByte('}')
	return b.String()
}
