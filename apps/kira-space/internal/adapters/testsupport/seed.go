package testsupport

import (
	"context"

	"github.com/jackc/pgx/v5"
)

// seedDatabase runs 0001_seed.sql against uri. Postgres's simple query protocol runs a multi-statement body
// as one message, which pgx's Exec uses with no arguments.
func seedDatabase(ctx context.Context, uri, sql string) error {
	conn, err := pgx.Connect(ctx, uri)
	if err != nil {
		return err
	}
	defer conn.Close(context.Background())

	_, err = conn.Exec(ctx, sql)
	return err
}

// bigRowsCount is the big_rows row count.
const bigRowsCount = 1_000_000

// seedBigRows fills app.big_rows (empty after seedDatabase) with a million rows and ANALYZEs it, so reltuples feeds the
// tree's "~N" detail and paging cases have real data.
func seedBigRows(ctx context.Context, uri string) error {
	conn, err := pgx.Connect(ctx, uri)
	if err != nil {
		return err
	}
	defer conn.Close(context.Background())

	if _, err := conn.Exec(ctx,
		"INSERT INTO app.big_rows SELECT i, md5(i::text) FROM generate_series(1, $1) i", bigRowsCount,
	); err != nil {
		return err
	}
	_, err = conn.Exec(ctx, "ANALYZE app.big_rows")
	return err
}
