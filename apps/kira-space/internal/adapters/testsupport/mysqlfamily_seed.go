package testsupport

import (
	"context"
	"database/sql"

	_ "github.com/go-sql-driver/mysql"
)

// seedMysqlFamilyDatabase runs seedSQL (a packages/db-fixtures/fixtures/*.sql file, unmodified) against dsn for StartMariadb
// and StartMysql.
func seedMysqlFamilyDatabase(ctx context.Context, dsn, seedSQL string) error {
	db, err := sql.Open("mysql", dsn)
	if err != nil {
		return err
	}
	defer db.Close()

	_, err = db.ExecContext(ctx, seedSQL)
	return err
}
