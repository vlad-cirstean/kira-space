package postgres

import (
	"context"
	"regexp"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// literalRenderer adapts LiteralRenderer to adapters.ValueRenderer; preview never touches params.
func literalRenderer(name string, value *string, _ *[]any) (string, error) {
	return adapters.LiteralRenderer(name, value)
}

// nativeEqualityTypes are text-class types whose = takes displayed text (char(n) pads, ::text
// trims); unknown types may lack = (xml, point).
var nativeEqualityTypes = regexp.MustCompile(`^(text|character|char|varchar|bpchar|name|uuid|citext|inet|cidr|macaddr8?|bit)\b`)

// expectColumn guards a text-class column of unknown type through its text form, the grid's
// displayed text.
func expectColumn(c model.ColumnMeta, quoted string) (string, bool) {
	base := strings.ToLower(c.DataType)
	if typeClassFor(base) == page.TypeClassText && !nativeEqualityTypes.MatchString(base) {
		return quoted + "::text", true
	}
	return quoted, true
}

// resolveTablePath is the three-segment database/schema/table form; other engines use
// ResolveDatabaseTablePath.
func resolveTablePath(path model.NodePath) (schema, table string, err error) {
	segs, err := adapters.RequirePath(path, "mutate", adapters.AnySeg("database"), adapters.Seg("schema"), adapters.Seg("table"))
	if err != nil {
		return "", "", err
	}
	return segs[1].Name, segs[2].Name, nil
}

// preview is synchronous: no catalog lookup, no network, trusts the plan's column names.
func preview(plan model.MutationPlan) ([]string, error) {
	schema, table, err := resolveTablePath(plan.Path)
	if err != nil {
		return nil, err
	}
	relationSQL := quoteIdent(schema) + "." + quoteIdent(table)
	return adapters.PreviewSQLMutation(plan, relationSQL, literalRenderer, quoteIdent)
}

// mutate runs the plan through RunRelationalMutate on the pinned connection.
func mutate(ctx context.Context, conn *trackedConn, op *adapters.OpCtx, track TrackQuery, readOnly bool, plan model.MutationPlan) (model.MutationResult, error) {
	resolve := func() (relationSQL, qualifiedName string, columns []model.ColumnMeta, primaryKey []string, err error) {
		schema, table, err := resolveTablePath(plan.Path)
		if err != nil {
			return "", "", nil, nil, err
		}
		// Fresh in this op: never trusts a renderer-sent column name without re-checking the
		// catalog.
		exec := execFor(conn, op, track)
		target, err := getReadTarget(ctx, exec, schema, table)
		if err != nil {
			return "", "", nil, nil, err
		}
		relationSQL = quoteIdent(schema) + "." + quoteIdent(table)
		qualifiedName = target.QualifiedName.Schema + "." + target.QualifiedName.Relation
		return relationSQL, qualifiedName, target.Columns, target.PrimaryKey, nil
	}

	execCommand := func(sql string, params []any) (int64, error) {
		return runCommand(ctx, conn, sql, params, op, track, CommandOptions{SuppressCommand: true})
	}

	// Rollback runs on a detached, timeout-bounded ctx: CheckNotStarted refuses a cancelled ctx,
	// leaving a stale open transaction.
	rollback := func(ctx context.Context) {
		// Wait for RunWithAbortRace goroutines before ROLLBACK; they race it on the
		// non-concurrency-safe *pgx.Conn.
		conn.waitInFlight()
		cleanupCtx, cancel := context.WithTimeout(context.WithoutCancel(ctx), endTransactionTimeout)
		defer cancel()
		_, _ = conn.Exec(cleanupCtx, "ROLLBACK")
	}

	// readOnly is enforced by RunRelationalMutate's AssertWritable, not only greyed out in the UI.
	return adapters.RunRelationalMutate(ctx, op, readOnly, plan, adapters.RelationalMutateDeps{
		Resolve: resolve, Quote: quoteIdent, Placeholder: dollarPlaceholder,
		TypeClassFor: typeClassFor, ExpectColumn: expectColumn, LiteralRenderer: literalRenderer,
		BeginSQL: "BEGIN", Exec: execCommand, Rollback: rollback,
	})
}
