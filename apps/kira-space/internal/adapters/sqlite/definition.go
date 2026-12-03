package sqlite

import (
	"database/sql"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// buildConstraints: SQLite has no CHECK-constraint catalog; a CHECK is visible only in the CREATE text the Source pane shows.
func buildConstraints(exec QueryExecutor, schema, table string, target ReadTarget) ([]model.ConstraintMeta, error) {
	var constraints []model.ConstraintMeta
	if len(target.PrimaryKey) > 0 {
		quoted := make([]string, len(target.PrimaryKey))
		for i, c := range target.PrimaryKey {
			quoted[i] = quoteIdent(c)
		}
		constraints = append(constraints, model.ConstraintMeta{
			Name: table + "_pkey", Type: "primaryKey",
			Definition: "(" + strings.Join(quoted, ", ") + ")",
		})
	}

	indexes, err := listIndexes(exec, schema, table)
	if err != nil {
		return nil, err
	}
	for _, idx := range indexes {
		if idx.Primary || !idx.Unique { // PK covered above; a plain index isn't a constraint
			continue
		}
		quoted := make([]string, len(idx.Columns))
		for i, c := range idx.Columns {
			quoted[i] = quoteIdent(c)
		}
		constraints = append(constraints, model.ConstraintMeta{
			Name: idx.Name, Type: "unique", Definition: "(" + strings.Join(quoted, ", ") + ")",
		})
	}

	fks, err := listForeignKeys(exec, schema, table)
	if err != nil {
		return nil, err
	}
	for _, fk := range fks {
		refPath, err := model.DecodePath("", fk.ReferencedPath)
		refTable := ""
		if err == nil && len(refPath.Segments) > 0 {
			refTable = refPath.Segments[len(refPath.Segments)-1].Name
		}
		quotedCols := make([]string, len(fk.Columns))
		for i, c := range fk.Columns {
			quotedCols[i] = quoteIdent(c)
		}
		quotedRefCols := make([]string, len(fk.ReferencedColumns))
		for i, c := range fk.ReferencedColumns {
			quotedRefCols[i] = quoteIdent(c)
		}
		constraints = append(constraints, model.ConstraintMeta{
			Name: fk.Name, Type: "foreignKey",
			Definition: "(" + strings.Join(quotedCols, ", ") + ") REFERENCES " + quoteIdent(refTable) +
				" (" + strings.Join(quotedRefCols, ", ") + ")",
		})
	}

	return constraints, nil
}

// buildDefinition returns sqlite_master.sql verbatim: it already is the CREATE statement, so it is asked, never composed.
func buildDefinition(exec QueryExecutor, segments []model.PathSegment, schema string, kind, name string) (model.ObjectDefinition, error) {
	masterType := "table"
	if kind == "view" {
		masterType = "view"
	}
	// Quoted "<schema>".sqlite_master: unqualified, it resolves to "main" and can shadow a same-named ATTACHed or TEMP table.
	var raw sql.NullString
	found := false
	err := exec("SELECT sql FROM "+quoteIdent(schema)+".sqlite_master WHERE type = ? AND name = ?", []any{masterType, name}, func(r *sql.Rows) error {
		found = true
		return r.Scan(&raw)
	})
	if err != nil {
		return model.ObjectDefinition{}, err
	}
	if !found || !raw.Valid || raw.String == "" {
		return model.ObjectDefinition{}, adapters.New(adapters.CodeQuery, `sqlite_master returned no definition for "`+schema+`"."`+name+`"`, nil)
	}
	statement := adapters.StripOneTrailingSemicolon(raw.String)

	statements := []string{statement}
	var constraints []model.ConstraintMeta
	var notes []string
	if kind == "table" {
		// Explicit indexes are separate catalog rows; without them the copied DDL recreates a table that scans where the
		// source seeks. Autoindexes carry no SQL and come back with their constraint.
		err := exec("SELECT sql FROM "+quoteIdent(schema)+".sqlite_master WHERE type = 'index' AND tbl_name = ? AND sql IS NOT NULL ORDER BY rowid", []any{name}, func(r *sql.Rows) error {
			var idx string
			if err := r.Scan(&idx); err != nil {
				return err
			}
			statements = append(statements, adapters.StripOneTrailingSemicolon(idx))
			return nil
		})
		if err != nil {
			return model.ObjectDefinition{}, err
		}
		target, err := getReadTarget(exec, schema, name)
		if err != nil {
			return model.ObjectDefinition{}, err
		}
		constraints, err = buildConstraints(exec, schema, name, target)
		if err != nil {
			return model.ObjectDefinition{}, err
		}
		notes = []string{
			"CHECK constraints, if any, appear only in the Source text above — SQLite has no separate " +
				"catalog for them.",
			"Triggers are not included.",
		}
	}

	return model.ObjectDefinition{
		Path: model.EncodePath(segments), Kind: kind, QualifiedName: schema + "." + name,
		Statements: statements, Language: "sql", Origin: "server", Notes: notes,
		Constraints: constraints, DocumentSchema: nil, Sections: []model.DefinitionSection{},
		GeneratedAt: time.Now().UTC().Format(time.RFC3339Nano),
	}, nil
}
