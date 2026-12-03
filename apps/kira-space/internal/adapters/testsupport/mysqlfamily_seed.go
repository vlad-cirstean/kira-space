package testsupport

import (
	"context"
	"database/sql"

	_ "github.com/go-sql-driver/mysql"
)

// seedMysqlFamilyDatabase runs seedSQL (an unmodified db-fixtures *.sql file) against dsn for
// StartMariadb and StartMysql.
func seedMysqlFamilyDatabase(ctx context.Context, dsn, seedSQL string) error {
	db, err := sql.Open("mysql", dsn)
	if err != nil {
		return err
	}
	defer db.Close()

	_, err = db.ExecContext(ctx, seedSQL)
	return err
}
