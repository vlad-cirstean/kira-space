package mysqlfamily

import (
	"context"
	"regexp"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// MySQL/MariaDB treat backslash as a string escape (Postgres and SQLite do not), so the preview literal
// doubles it before quote escaping. Preview only; mutate() binds placeholders.
func literalRenderer(name string, value *string, _ *[]any) (string, error) {
	if value == nil {
		return adapters.LiteralRenderer(name, value)
	}
	escaped := strings.ReplaceAll(*value, `\`, `\\`)
	return adapters.LiteralRenderer(name, &escaped)
}

// singlePrecision matches FLOAT: the server prints fewer digits than it compares, so `WHERE f = '0.1'`
// never matches and the guard would always conflict. Left out of the guard.
var singlePrecision = regexp.MustCompile(`^float\b`)

func expectColumn(c model.ColumnMeta, quoted string) (string, bool) {
	return quoted, !singlePrecision.MatchString(strings.ToLower(c.DataType))
}

// preview is mutate.ts's preview — synchronous: no catalog lookup, no network.
func preview(plan model.MutationPlan) ([]string, error) {
	database, table, err := adapters.ResolveDatabaseTablePath(plan.Path)
	if err != nil {
		return nil, err
	}
	relationSQL := quoteIdent(database) + "." + quoteIdent(table)
	return adapters.PreviewSQLMutation(plan, relationSQL, literalRenderer, quoteIdent)
}

// mutate is mutate.ts's mutate.
func mutate(ctx context.Context, conn Entry, op *adapters.OpCtx, track TrackQuery, readOnly bool, plan model.MutationPlan) (model.MutationResult, error) {
	resolve := func() (relationSQL, qualifiedName string, columns []model.ColumnMeta, primaryKey []string, err error) {
		database, table, err := adapters.ResolveDatabaseTablePath(plan.Path)
		if err != nil {
			return "", "", nil, nil, err
		}
		exec := execFor(conn, op, track)
		target, err := getReadTarget(ctx, exec, database, table)
		if err != nil {
			return "", "", nil, nil, err
		}
		relationSQL = quoteIdent(database) + "." + quoteIdent(table)
		qualifiedName = target.QualifiedName.Database + "." + target.QualifiedName.Table
		return relationSQL, qualifiedName, target.Columns, target.PrimaryKey, nil
	}

	execCommand := func(sql string, params []any) (int64, error) {
		return runCommand(ctx, conn, sql, params, op, track, CommandOptions{SuppressCommand: true})
	}

	// Rollback runs on a detached, timeout-bounded ctx: runCommand's CheckNotStarted refuses on a cancelled
	// ctx, leaving the pinned conn in a stale open transaction.
	rollback := func(ctx context.Context) {
		// F2: wait for every RunWithAbortRace goroutine this mutate's own statements spawned to
		// actually finish touching conn before issuing ROLLBACK on it.
		conn.waitInFlight()
		cleanupCtx, cancel := context.WithTimeout(context.WithoutCancel(ctx), endTransactionTimeout)
		defer cancel()
		_, _ = conn.ExecContext(cleanupCtx, "ROLLBACK")
	}

	return adapters.RunRelationalMutate(ctx, op, readOnly, plan, adapters.RelationalMutateDeps{
		Resolve: resolve, Quote: quoteIdent, Placeholder: questionPlaceholder,
		TypeClassFor: typeClassFor, ExpectColumn: expectColumn, LiteralRenderer: literalRenderer,
		BeginSQL: "START TRANSACTION", Exec: execCommand, Rollback: rollback,
	})
}
