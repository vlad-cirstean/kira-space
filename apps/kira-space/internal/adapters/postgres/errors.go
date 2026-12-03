// Package postgres is the pgx/v5 adapter: native *pgx.Conn (no database/sql, no pgxpool), one Conn per (connection,
// database) in an 8-entry LRU.
package postgres

import (
	"errors"

	"github.com/jackc/pgx/v5/pgconn"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
)

// mapError maps a pgx or server error to an *adapters.Error; anything else is E_QUERY.
func mapError(err error) *adapters.Error {
	if err == nil {
		return nil
	}
	message := err.Error()

	var pgErr *pgconn.PgError
	if errors.As(err, &pgErr) {
		switch pgErr.Code {
		case "28P01", "28000":
			return adapters.New(adapters.CodeAuth, message, err)
		case "57014":
			return adapters.New(adapters.CodeCancelled, message, err)
		case "25006":
			return adapters.New(adapters.CodeQuery, message, adapters.RefusedWrite(err))
		}
		return adapters.New(adapters.CodeQuery, message, err)
	}

	if ne := adapters.ClassifyNetError(err); ne.DNS || ne.Refused || ne.NetTimeout {
		return adapters.New(adapters.CodeConnect, message, err)
	}

	return adapters.New(adapters.CodeQuery, message, err)
}
