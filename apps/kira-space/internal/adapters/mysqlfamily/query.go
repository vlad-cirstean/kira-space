package mysqlfamily

import (
	"context"
	"database/sql"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// RunningQuery is the running statement's identity, which Cancel aims KILL QUERY at.
type RunningQuery struct {
	ThreadID uint32
	// Guard is the query's connection; Cancel registers there so it is not reused while a cancel
	// can still reach it.
	Guard *adapters.ConnGuard
}

// TrackQuery registers a running query and returns its release for when the statement settles;
// trackerFor identity-checks.
type TrackQuery func(RunningQuery) (release func())

// QueryOptions configures one query; runArrayQuery always scans positionally, so there is no
// row-mode selector.
type QueryOptions struct {
	// LogParams appends the bound parameter values to the logged command, read path only.
	LogParams bool
}

var setCommand = adapters.SetCommand

// runArrayQuery scans rows as []*string via cellText; only Cancel's KILL QUERY aborts it.
func runArrayQuery(ctx context.Context, conn Entry, query string, params []any, op *adapters.OpCtx, track TrackQuery, opts QueryOptions) ([][]*string, error) {
	setCommand(op, query, params, opts.LogParams)
	if err := adapters.CheckNotStarted(ctx); err != nil {
		return nil, err
	}

	release := track(conn.running())
	done := conn.track()

	return adapters.RunWithAbortRace(ctx, func() { release(); done() }, func(queryCtx context.Context) ([][]*string, error) {
		rows, err := conn.QueryContext(queryCtx, query, params...)
		if err != nil {
			return nil, mapError(err)
		}
		defer rows.Close()

		types, err := rows.ColumnTypes()
		if err != nil {
			return nil, mapError(err)
		}
		dbTypes := make([]string, len(types))
		for i, t := range types {
			dbTypes[i] = t.DatabaseTypeName()
		}

		// raw/dest are scan scratch reused per row; cellText copies each non-nil cell.
		raw := make([]sql.RawBytes, len(types))
		dest := make([]any, len(types))
		for i := range raw {
			dest[i] = &raw[i]
		}

		var out [][]*string
		for rows.Next() {
			if err := rows.Scan(dest...); err != nil {
				return nil, mapError(err)
			}
			cells := make([]*string, len(types))
			for i, r := range raw {
				if r == nil {
					continue
				}
				text := cellText(r, dbTypes[i])
				cells[i] = &text
			}
			out = append(out, cells)
		}
		if err := rows.Err(); err != nil {
			return nil, mapError(err)
		}
		return out, nil
	})
}

// streamArrayQuery calls onRow per row with an owned []*string; runArrayQuery stays for counts and
// catalogs.
func streamArrayQuery(ctx context.Context, conn Entry, query string, params []any, op *adapters.OpCtx, track TrackQuery, opts QueryOptions, onRow func(row []*string) error) error {
	setCommand(op, query, params, opts.LogParams)
	if err := adapters.CheckNotStarted(ctx); err != nil {
		return err
	}

	release := track(conn.running())
	done := conn.track()

	_, err := adapters.RunWithAbortRace(ctx, func() { release(); done() }, func(queryCtx context.Context) (struct{}, error) {
		rows, err := conn.QueryContext(queryCtx, query, params...)
		if err != nil {
			return struct{}{}, mapError(err)
		}
		defer rows.Close()

		types, err := rows.ColumnTypes()
		if err != nil {
			return struct{}{}, mapError(err)
		}
		dbTypes := make([]string, len(types))
		for i, t := range types {
			dbTypes[i] = t.DatabaseTypeName()
		}

		// raw/dest are pure scan scratch — see runArrayQuery's identical comment above.
		raw := make([]sql.RawBytes, len(types))
		dest := make([]any, len(types))
		for i := range raw {
			dest[i] = &raw[i]
		}

		for rows.Next() {
			if err := rows.Scan(dest...); err != nil {
				return struct{}{}, mapError(err)
			}
			cells := make([]*string, len(types))
			for i, r := range raw {
				if r == nil {
					continue
				}
				text := cellText(r, dbTypes[i])
				cells[i] = &text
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

// CommandOptions configures runCommand.
type CommandOptions struct {
	// SuppressCommand: setCommand already ran once for the whole batch; do not call it again.
	SuppressCommand bool
}

// runCommand runs row-less statements (UPDATE, DELETE, INSERT, transaction control), reporting
// affected rows.
func runCommand(ctx context.Context, conn Entry, query string, params []any, op *adapters.OpCtx, track TrackQuery, opts CommandOptions) (int64, error) {
	if !opts.SuppressCommand {
		op.SetCommand(query)
	}
	if err := adapters.CheckNotStarted(ctx); err != nil {
		return 0, err
	}

	release := track(conn.running())
	done := conn.track()

	return adapters.RunWithAbortRace(ctx, func() { release(); done() }, func(queryCtx context.Context) (int64, error) {
		result, err := conn.ExecContext(queryCtx, query, params...)
		if err != nil {
			return 0, mapError(err)
		}
		n, err := result.RowsAffected()
		if err != nil {
			return 0, mapError(err)
		}
		return n, nil
	})
}
