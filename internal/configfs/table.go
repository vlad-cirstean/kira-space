package configfs

import (
	"database/sql"
	"fmt"

	"github.com/kirathecat/kira-studio/internal/kiraschema"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

// TableProjection is a Projection over the config_last_valid table of an app DB, one row per file
// of a folder.
type TableProjection struct {
	DB      *sql.DB
	Folder  string
	Dialect sqlb.Dialect
}

func (t TableProjection) Snapshot() (map[string]string, error) {
	c := kiraschema.ConfigLastValid
	sb := t.Dialect.Select(c.File, c.ValueJSON).From(c.Table)
	sb.Where(sb.Equal(c.Folder, t.Folder))
	rows, err := sqlb.Query(t.DB, sb)
	if err != nil {
		return nil, fmt.Errorf("configfs: query last valid %s: %w", t.Folder, err)
	}
	defer rows.Close()
	out := map[string]string{}
	for rows.Next() {
		var file, js string
		if err := rows.Scan(&file, &js); err != nil {
			return nil, fmt.Errorf("configfs: scan last valid %s: %w", t.Folder, err)
		}
		out[file] = js
	}
	if err := rows.Err(); err != nil {
		return nil, fmt.Errorf("configfs: last valid rows %s: %w", t.Folder, err)
	}
	return out, nil
}
