package postgres

import (
	"context"

	"github.com/jackc/pgx/v5"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// RunningQuery is query.ts's RunningQuery.
type RunningQuery struct {
	BackendPID uint32
	// Guard is the connection the query runs on: Cancel registers its pending cancel there so the
	// connection is not handed to the next op while the cancel can still reach its backend.
	Guard *adapters.ConnGuard
}

// TrackQuery registers a running query and returns its release, called when the statement settles; the
// identity check is in adapter.go's trackerFor.
type TrackQuery func(RunningQuery) (release func())

// QueryOptions is query.ts's, minus RowMode: runArrayQuery/runCommand are its two row-mode branches.
type QueryOptions struct {
	// TextMode requests pgx.QueryExecModeSimpleProtocol — the read/console path's identity type
	// parsing, never catalog queries.
	TextMode bool
	// LogParams appends the bound parameter values to the logged command ( step 6), read path only.
	LogParams bool
}

var setCommand = adapters.SetCommand

func queryArgs(textMode bool, params []any) []any {
	if textMode {
		return append([]any{pgx.QueryExecModeSimpleProtocol}, params...)
	}
	return params
}

// runArrayQuery scans every row as []*string (nil for NULL). The server-side kill is adapter.go's Cancel
// (pg_cancel_backend on a side connection); this function must not abort the query itself (see
// adapters.RunWithAbortRace).
func runArrayQuery(ctx context.Context, conn *trackedConn, sql string, params []any, op *adapters.OpCtx, track TrackQuery, opts QueryOptions) ([][]*string, error) {
	setCommand(op, sql, params, opts.LogParams)
	if err := adapters.CheckNotStarted(ctx); err != nil {
		return nil, err
	}

	release := track(conn.running())
	done := conn.track()

	return adapters.RunWithAbortRace(ctx, func() { release(); done() }, func(queryCtx context.Context) ([][]*string, error) {
		rows, err := conn.Query(queryCtx, sql, queryArgs(opts.TextMode, params)...)
		if err != nil {
			return nil, mapError(err)
		}
		defer rows.Close()

		width := len(rows.FieldDescriptions())
		var out [][]*string
		for rows.Next() {
			dest := make([]any, width)
			cells := make([]*string, width)
			for i := range cells {
				dest[i] = &cells[i]
			}
			if err := rows.Scan(dest...); err != nil {
				return nil, mapError(err)
			}
			out = append(out, cells)
		}
		if err := rows.Err(); err != nil {
			return nil, mapError(err)
		}
		return out, nil
	})
}

// streamArrayQuery calls onRow once per row with a []*string the callback owns (safe to retain), instead of
// materializing every row.
func streamArrayQuery(ctx context.Context, conn *trackedConn, sql string, params []any, op *adapters.OpCtx, track TrackQuery, opts QueryOptions, onRow func(row []*string) error) error {
	setCommand(op, sql, params, opts.LogParams)
	if err := adapters.CheckNotStarted(ctx); err != nil {
		return err
	}

	release := track(conn.running())
	done := conn.track()

	_, err := adapters.RunWithAbortRace(ctx, func() { release(); done() }, func(queryCtx context.Context) (struct{}, error) {
		rows, err := conn.Query(queryCtx, sql, queryArgs(opts.TextMode, params)...)
		if err != nil {
			return struct{}{}, mapError(err)
		}
		defer rows.Close()

		width := len(rows.FieldDescriptions())
		for rows.Next() {
			dest := make([]any, width)
			cells := make([]*string, width)
			for i := range cells {
				dest[i] = &cells[i]
			}
			if err := rows.Scan(dest...); err != nil {
				return struct{}{}, mapError(err)
			}
			if err := onRow(cells); err != nil {
				return struct{}{}, err
			}
		}
		if err := rows.Err(); err != nil {
			return struct{}{}, mapError(err)
		}
		return struct{}{}, nil
	})
	return err
}

// CommandOptions is query.ts's CommandOptions.
type CommandOptions struct {
	// SuppressCommand: setCommand was already called once for the whole batch (P5) — do not call
	// it again.
	SuppressCommand bool
}

// runCommand is query.ts's runCommand: an UPDATE/DELETE/INSERT/BEGIN/COMMIT/ROLLBACK has no rows
// worth returning, only the number of rows it affected.
func runCommand(ctx context.Context, conn *trackedConn, sql string, params []any, op *adapters.OpCtx, track TrackQuery, opts CommandOptions) (int64, error) {
	if !opts.SuppressCommand {
		op.SetCommand(sql)
	}
	if err := adapters.CheckNotStarted(ctx); err != nil {
		return 0, err
	}

	release := track(conn.running())
	done := conn.track()

	return adapters.RunWithAbortRace(ctx, func() { release(); done() }, func(queryCtx context.Context) (int64, error) {
		tag, err := conn.Exec(queryCtx, sql, params...)
		if err != nil {
			return 0, mapError(err)
		}
		return tag.RowsAffected(), nil
	})
}
