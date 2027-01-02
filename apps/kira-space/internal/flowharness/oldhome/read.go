package oldhome

import (
	"crypto/sha256"
	"database/sql"
	"encoding/hex"
	"encoding/json"
	"errors"
	"fmt"
	"io/fs"
	"maps"
	"os"
	"path/filepath"
	"slices"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// Databases are the files Read looks for; data.db appears once the block's rows have moved.
var Databases = []string{"kira.db", "review.db", "data.db"}

// SplitTables hold rows of both sides, each row in one of kira.db and data.db. A test of
// tools/coremap/areas holds the list equal to its own: this package imports nothing of the app.
var SplitTables = []string{"config_last_valid", "runner_grants", "secret_values"}

// Row is one row's columns as text, "NULL" for a null. Text that reads like a null, a number or a
// blob is quoted, so the type stays part of the value.
type Row map[string]string

// Table is one table's rows by primary key.
type Table struct {
	DB   string
	Rows map[string]Row
}

// State is all a home holds.
type State struct {
	// Versions is schema_version per database file.
	Versions map[string]int
	Tables   map[string]*Table
	// Doubled are tables found in more than one file, the split ones apart.
	Doubled []string
	// Files is the hash of each file below config/ and tasks/.
	Files map[string]string
}

// Clone copies s, so a step may change the copy.
func (s *State) Clone() *State {
	out := &State{Versions: maps.Clone(s.Versions), Tables: map[string]*Table{}, Doubled: slices.Clone(s.Doubled), Files: maps.Clone(s.Files)}
	for name, t := range s.Tables {
		c := &Table{DB: t.DB, Rows: make(map[string]Row, len(t.Rows))}
		for k, r := range t.Rows {
			c.Rows[k] = maps.Clone(r)
		}
		out.Tables[name] = c
	}
	return out
}

type column struct {
	name string
	pk   int
}

// tableColumns lists every table's stored columns, so a new table is never missed.
func tableColumns(db *sql.DB) (map[string][]column, error) {
	rows, err := db.Query(`SELECT m.name, p.name, p.pk FROM sqlite_master m, pragma_table_info(m.name) p WHERE m.type = 'table'`)
	if err != nil {
		return nil, err
	}
	defer func() { _ = rows.Close() }()
	out := map[string][]column{}
	for rows.Next() {
		var table string
		var c column
		if err := rows.Scan(&table, &c.name, &c.pk); err != nil {
			return nil, err
		}
		out[table] = append(out[table], c)
	}
	return out, rows.Err()
}

// Read reads every table of every database below space, and hashes its config and task files. It
// writes nothing.
func Read(space string) (*State, error) {
	s := &State{Versions: map[string]int{}, Tables: map[string]*Table{}, Files: map[string]string{}}
	for _, name := range Databases {
		p := filepath.Join(space, name)
		if _, err := os.Stat(p); errors.Is(err, fs.ErrNotExist) {
			continue
		}
		if err := s.readDB(name, p); err != nil {
			return nil, fmt.Errorf("oldhome: read %s: %w", name, err)
		}
	}
	for _, dir := range []string{"config", "tasks"} {
		err := filepath.WalkDir(filepath.Join(space, dir), func(p string, d fs.DirEntry, err error) error {
			if errors.Is(err, fs.ErrNotExist) {
				return nil
			}
			if err != nil || !d.Type().IsRegular() {
				return err
			}
			b, err := os.ReadFile(p)
			if err != nil {
				return err
			}
			rel, err := filepath.Rel(space, p)
			if err != nil {
				return err
			}
			sum := sha256.Sum256(b)
			s.Files[filepath.ToSlash(rel)] = hex.EncodeToString(sum[:])
			return nil
		})
		if err != nil {
			return nil, fmt.Errorf("oldhome: read %s: %w", dir, err)
		}
	}
	return s, nil
}

func (s *State) readDB(name, p string) (err error) {
	db, err := sqlitex.OpenReadOnly(p)
	if err != nil {
		return err
	}
	defer func() { err = errors.Join(err, db.Close()) }()
	columns, err := tableColumns(db)
	if err != nil {
		return err
	}
	for table, cols := range columns {
		if table == "schema_version" {
			var v int
			if err := db.QueryRow(`SELECT version FROM schema_version`).Scan(&v); err != nil {
				return err
			}
			s.Versions[name] = v
			continue
		}
		held := s.Tables[table]
		if held != nil && !slices.Contains(SplitTables, table) {
			s.Doubled = append(s.Doubled, table)
			continue
		}
		rows, err := readRows(db, table, cols)
		if err != nil {
			return fmt.Errorf("%s: %w", table, err)
		}
		if held == nil {
			s.Tables[table] = &Table{DB: name, Rows: rows}
			continue
		}
		join(held.Rows, rows, name)
	}
	return nil
}

// join adds the rows of a split table's second file. A row in both shows as one more row.
func join(into, rows map[string]Row, db string) {
	for k, r := range rows {
		if into[k] != nil {
			k += " in " + db + " too"
		}
		into[k] = r
	}
}

func readRows(db *sql.DB, table string, cols []column) (map[string]Row, error) {
	names := make([]string, len(cols))
	for i, c := range cols {
		names[i] = strconv.Quote(c.name)
	}
	keys := keyColumns(cols)
	rows, err := db.Query("SELECT " + strings.Join(names, ",") + " FROM " + strconv.Quote(table))
	if err != nil {
		return nil, err
	}
	defer func() { _ = rows.Close() }()
	out := map[string]Row{}
	for rows.Next() {
		values := make([]any, len(cols))
		ptrs := make([]any, len(cols))
		for i := range values {
			ptrs[i] = &values[i]
		}
		if err := rows.Scan(ptrs...); err != nil {
			return nil, err
		}
		r := Row{}
		for i, c := range cols {
			r[c.name] = text(values[i])
		}
		key := make([]string, len(keys))
		for i, k := range keys {
			key[i] = r[k]
		}
		k := strings.Join(key, "|")
		// A table without a key may hold equal rows.
		for n := 2; out[k] != nil; n++ {
			k = strings.Join(key, "|") + "#" + strconv.Itoa(n)
		}
		out[k] = r
	}
	return out, rows.Err()
}

// keyColumns is the primary key in its own order, else every column.
func keyColumns(cols []column) []string {
	pk := slices.DeleteFunc(slices.Clone(cols), func(c column) bool { return c.pk == 0 })
	if len(pk) == 0 {
		pk = cols
	} else {
		slices.SortFunc(pk, func(a, b column) int { return a.pk - b.pk })
	}
	out := make([]string, len(pk))
	for i, c := range pk {
		out[i] = c.name
	}
	return out
}

// text writes a value so that only equal values of one type give equal text.
func text(v any) string {
	switch v := v.(type) {
	case nil:
		return "NULL"
	case []byte:
		return "x'" + hex.EncodeToString(v) + "'"
	case string:
		_, err := strconv.ParseFloat(v, 64)
		if err == nil || v == "NULL" || strings.HasPrefix(v, "'") || strings.HasPrefix(v, "x'") || strings.HasPrefix(v, asJSON) {
			return "'" + v + "'"
		}
		return v
	case float64:
		s := strconv.FormatFloat(v, 'g', -1, 64)
		if !strings.ContainsAny(s, ".eIN") {
			s += ".0"
		}
		return s
	default:
		return fmt.Sprint(v)
	}
}

// plain is the text of a value text quoted.
func plain(s string) string {
	if len(s) > 1 && s[0] == '\'' && s[len(s)-1] == '\'' {
		return s[1 : len(s)-1]
	}
	return s
}

// asJSON marks an expected value that a step or start rule wrote as JSON again: such a column is
// compared by meaning, every other value byte for byte.
const asJSON = "\x01"

func rewrote(doc []byte) string { return asJSON + canonicalJSON(string(doc)) }

// same reports whether a value found is the one wanted.
func same(want, got string) bool {
	if doc, ok := strings.CutPrefix(want, asJSON); ok {
		return doc == canonicalJSON(got)
	}
	return want == got
}

func canonicalJSON(s string) string {
	if s == "" || (s[0] != '{' && s[0] != '[') {
		return s
	}
	var v any
	d := json.NewDecoder(strings.NewReader(s))
	d.UseNumber()
	if d.Decode(&v) != nil || d.More() {
		return s
	}
	b, err := json.Marshal(v)
	if err != nil {
		return s
	}
	return string(b)
}
