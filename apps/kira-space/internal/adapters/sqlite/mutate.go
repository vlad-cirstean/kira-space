package sqlite

import (
	"context"
	"database/sql"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// endTransactionTimeout bounds the cleanup ROLLBACK. It must run even on a cancelled ctx, which ExecContext refuses without
// reaching the driver, leaving the pooled conn inside a stale BEGIN IMMEDIATE.
const endTransactionTimeout = 5 * time.Second

// literalRenderer adapts LiteralRenderer to adapters.ValueRenderer; preview never touches params.
func literalRenderer(name string, value *string, _ *[]any) (string, error) {
	return adapters.LiteralRenderer(name, value)
}

// preview is synchronous: no catalog lookup, no network.
func preview(plan model.MutationPlan) ([]string, error) {
	database, table, err := adapters.ResolveDatabaseTablePath(plan.Path)
	if err != nil {
		return nil, err
	}
	relationSQL := quoteIdent(database) + "." + quoteIdent(table)
	return adapters.PreviewSQLMutation(plan, relationSQL, literalRenderer, quoteIdent)
}

// mutate uses BEGIN IMMEDIATE, not a deferred BEGIN, so a contended file fails before a row has changed rather than mid-batch.
func mutate(ctx context.Context, conn *sql.Conn, op *adapters.OpCtx, readOnly bool, plan model.MutationPlan) (model.MutationResult, error) {
	resolve := func() (relationSQL, qualifiedName string, columns []model.ColumnMeta, primaryKey []string, err error) {
		database, table, err := adapters.ResolveDatabaseTablePath(plan.Path)
		if err != nil {
			return "", "", nil, nil, err
		}
		// Fresh in this same op: never trusts a column name the renderer sent without re-checking it against the catalog.
		exec := execFor(ctx, conn, op)
		target, err := getReadTarget(exec, database, table)
		if err != nil {
			return "", "", nil, nil, err
		}
		relationSQL = quoteIdent(database) + "." + quoteIdent(table)
		qualifiedName = target.QualifiedName.Database + "." + target.QualifiedName.Table
		return relationSQL, qualifiedName, target.Columns, target.PrimaryKey, nil
	}

	execCommand := func(sqlText string, params []any) (int64, error) {
		return runCommand(ctx, conn, sqlText, params, op, true)
	}
	// rollback runs on its own detached, timeout-bounded ctx: on a cancelled ctx ExecContext never reaches the driver.
	rollback := func(ctx context.Context) {
		cleanupCtx, cancel := context.WithTimeout(context.WithoutCancel(ctx), endTransactionTimeout)
		defer cancel()
		_, _ = runCommand(cleanupCtx, conn, "ROLLBACK", nil, op, true)
	}

	// The table's rowid, though used internally for keyset paging, is never an acceptable key: the renderer never shows it.
	return adapters.RunRelationalMutate(ctx, op, readOnly, plan, adapters.RelationalMutateDeps{
		Resolve: resolve, Quote: quoteIdent, Placeholder: questionPlaceholder,
		TypeClassFor: typeClassFor, LiteralRenderer: literalRenderer,
		BeginSQL: "BEGIN IMMEDIATE", Exec: execCommand, Rollback: rollback,
	})
}
