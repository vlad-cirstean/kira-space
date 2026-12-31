// Package migrations embeds review.db's schema steps. 0008 is the baseline.
package migrations

import (
	"embed"

	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

//go:embed *.sql
var files embed.FS

var names = []sqlitex.MigrationSource{
	{Version: 8, Name: "p557_baseline", File: "0008_p557_baseline.sql"},
	{Version: 9, Name: "p998_comment_replies", File: "0009_p998_comment_replies.sql"},
}

// All returns every migration in ascending version order.
func All() ([]sqlitex.Migration, error) {
	return sqlitex.LoadMigrations(files, names)
}
