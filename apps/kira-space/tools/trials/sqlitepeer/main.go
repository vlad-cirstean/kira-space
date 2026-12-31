// Command sqlitepeer is the Go side of the SQLite trial: it writes, upgrades, dumps and locks
// database files with the app's own driver and pragmas.
package main

import (
	"context"
	"database/sql"
	"encoding/hex"
	"errors"
	"fmt"
	"math/rand/v2"
	"os"
	"path/filepath"
	"regexp"
	"sort"
	"strconv"
	"strings"
	"time"

	reviewmigrations "github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview/migrations"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/migrations"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

func main() {
	if err := run(os.Args[1:]); err != nil {
		fmt.Fprintln(os.Stderr, "sqlitepeer:", err)
		os.Exit(1)
	}
}

func run(args []string) error {
	if len(args) < 2 {
		return errors.New("usage: sqlitepeer <command> <path> [...]")
	}
	cmd, path := args[0], args[1]
	switch cmd {
	case "make":
		return makeFiles(path)
	case "upgrade":
		extra := ""
		if len(args) > 3 {
			extra = args[3]
		}
		return upgrade(path, args[2], extra)
	}
	db, err := sqlitex.Open(path)
	if err != nil {
		return err
	}
	defer db.Close()
	switch cmd {
	case "dump":
		return dump(db)
	case "check":
		return check(db)
	case "write":
		return write(db, args[2], 20)
	case "count":
		var n int
		if err := db.QueryRow(`SELECT count(*) FROM settings WHERE key LIKE ?`, args[2]+"%").Scan(&n); err != nil {
			return err
		}
		fmt.Println(n)
		return nil
	case "walkill":
		if err := write(db, "walkill", 50); err != nil {
			return err
		}
		fmt.Println("committed")
		time.Sleep(time.Hour)
		return nil
	case "hold":
		ms, err := strconv.Atoi(args[2])
		if err != nil {
			return err
		}
		return hold(db, time.Duration(ms)*time.Millisecond)
	case "trywrite":
		// Open first, then wait for the caller to take its lock.
		fmt.Println("ready")
		if _, err := fmt.Scanln(); err != nil && err.Error() != "unexpected newline" {
			return err
		}
		start := time.Now()
		err := write(db, "go-try", 1)
		fmt.Printf("%d %v\n", time.Since(start).Milliseconds(), err)
		return nil
	case "info":
		return info(db)
	}
	return fmt.Errorf("unknown command %q", cmd)
}

func steps(kind string) ([]sqlitex.Migration, error) {
	if kind == "review" {
		return reviewmigrations.All()
	}
	return migrations.All()
}

func upgrade(path, kind, extra string) error {
	all, err := steps(kind)
	if err != nil {
		return err
	}
	if extra != "" {
		text, err := os.ReadFile(extra)
		if err != nil {
			return err
		}
		first, _, _ := strings.Cut(string(text), "\n")
		all = append(all, sqlitex.Migration{
			Version: all[len(all)-1].Version + 1, Name: "trial", SQL: string(text),
			ForeignKeysOff: strings.TrimSpace(first) == sqlitex.ForeignKeysOffMarker,
		})
	}
	db, err := sqlitex.Open(path)
	if err != nil {
		return err
	}
	defer db.Close()
	return sqlitex.Migrate(db, all)
}

func makeFiles(dir string) error {
	for _, f := range []struct {
		file, kind string
		baseOnly   bool
	}{{"kira-old.db", "storage", true}, {"kira-new.db", "storage", false}, {"review.db", "review", true}} {
		all, err := steps(f.kind)
		if err != nil {
			return err
		}
		if f.baseOnly {
			all = all[:1]
		}
		db, err := sqlitex.Open(filepath.Join(dir, f.file))
		if err != nil {
			return err
		}
		if err := sqlitex.Migrate(db, all); err != nil {
			return err
		}
		if err := seed(db); err != nil {
			return fmt.Errorf("%s: %w", f.file, err)
		}
		if err := db.Close(); err != nil {
			return err
		}
	}
	return nil
}

func strs(db *sql.DB, query string, args ...any) ([][]string, error) {
	rows, err := db.Query(query, args...)
	if err != nil {
		return nil, fmt.Errorf("%s: %w", query, err)
	}
	defer rows.Close()
	cols, err := rows.Columns()
	if err != nil {
		return nil, err
	}
	var out [][]string
	for rows.Next() {
		cells := make([]sql.NullString, len(cols))
		ptrs := make([]any, len(cols))
		for i := range cells {
			ptrs[i] = &cells[i]
		}
		if err := rows.Scan(ptrs...); err != nil {
			return nil, err
		}
		line := make([]string, len(cols))
		for i, c := range cells {
			line[i] = c.String
		}
		out = append(out, line)
	}
	return out, rows.Err()
}

func quote(name string) string { return `"` + strings.ReplaceAll(name, `"`, `""`) + `"` }

func tableNames(db *sql.DB) ([]string, error) {
	rows, err := strs(db, `SELECT name FROM sqlite_master WHERE type='table' AND name NOT LIKE 'sqlite\_%' ESCAPE '\' ORDER BY name`)
	if err != nil {
		return nil, err
	}
	var out []string
	for _, r := range rows {
		out = append(out, r[0])
	}
	return out, nil
}

// dump prints pragmas, schema text and every cell with its storage type.
func dump(db *sql.DB) error {
	for _, p := range []string{"auto_vacuum", "journal_mode", "encoding", "page_size", "user_version"} {
		r, err := strs(db, "PRAGMA "+p)
		if err != nil {
			return err
		}
		fmt.Println("pragma", p, r[0][0])
	}
	schema, err := strs(db, `SELECT type, name, tbl_name, hex(coalesce(sql,'')) FROM sqlite_master ORDER BY type, name`)
	if err != nil {
		return err
	}
	for _, r := range schema {
		fmt.Println("schema", strings.Join(r, " "))
	}
	tables, err := tableNames(db)
	if err != nil {
		return err
	}
	for _, t := range tables {
		cols, err := strs(db, `SELECT name FROM pragma_table_xinfo(?)`, t)
		if err != nil {
			return err
		}
		exprs := make([]string, len(cols))
		order := make([]string, len(cols))
		for i, c := range cols {
			exprs[i] = fmt.Sprintf("typeof(%[1]s)||':'||hex(%[1]s)", quote(c[0]))
			order[i] = strconv.Itoa(i + 1)
		}
		rows, err := strs(db, "SELECT "+strings.Join(exprs, ",")+" FROM "+quote(t)+" ORDER BY "+strings.Join(order, ","))
		if err != nil {
			return err
		}
		for _, r := range rows {
			fmt.Println("row", t, strings.Join(r, "|"))
		}
	}
	return nil
}

func check(db *sql.DB) error {
	r, err := strs(db, "PRAGMA integrity_check")
	if err != nil {
		return err
	}
	if len(r) != 1 || r[0][0] != "ok" {
		return fmt.Errorf("integrity_check: %v", r)
	}
	fk, err := strs(db, "PRAGMA foreign_key_check")
	if err != nil {
		return err
	}
	if len(fk) != 0 {
		return fmt.Errorf("foreign_key_check: %v", fk)
	}
	fmt.Println("ok")
	return nil
}

func write(db *sql.DB, tag string, n int) error {
	for i := range n {
		_, err := db.Exec(`INSERT INTO settings (key, value) VALUES (?, ?)`,
			fmt.Sprintf("%s-%03d", tag, i), `{"by":"go","text":"héllo 猫"}`)
		if err != nil {
			return err
		}
	}
	return nil
}

func hold(db *sql.DB, d time.Duration) error {
	ctx := context.Background()
	conn, err := db.Conn(ctx)
	if err != nil {
		return err
	}
	defer conn.Close()
	for _, q := range []string{
		"BEGIN IMMEDIATE",
		`INSERT OR REPLACE INTO settings (key, value) VALUES ('held-go', '{}')`,
	} {
		if _, err := conn.ExecContext(ctx, q); err != nil {
			return err
		}
	}
	fmt.Println("locked")
	time.Sleep(d)
	_, err = conn.ExecContext(ctx, "COMMIT")
	return err
}

func info(db *sql.DB) error {
	v, err := strs(db, "SELECT sqlite_version()")
	if err != nil {
		return err
	}
	fmt.Println("version", v[0][0])
	opts, err := strs(db, "PRAGMA compile_options")
	if err != nil {
		return err
	}
	for _, o := range opts {
		fmt.Println("option", o[0])
	}
	like, err := strs(db, "SELECT x'616263' LIKE 'a%'")
	if err != nil {
		return err
	}
	fmt.Println("likeblob", like[0][0])
	return nil
}

var (
	inList    = regexp.MustCompile(`(\w+)\s+IN\s*\(([^()]*)\)`)
	equals    = regexp.MustCompile(`CHECK \((\w+) = '(\w+)'\)`)
	jsonValid = regexp.MustCompile(`json_valid\((\w+)\)`)
)

// extra holds values the upgrade steps act on, keyed by table.column.
var extra = map[string][]any{
	"settings.key":         {"agent.reviewDetailsEdits", "agent.rejectStaleDrafts", "agent.reviewTaskWrites", "tracking.changeRequest", "tracking.branch"},
	"ade_task_events.kind": {"waiting.set", "status.set", "auto.undo", "auto.accept"},
	"ade_task_events.data": {`{"waitingOn":"review"}`, `{"cause":"task.create"}`, `{"cause":"other","to":"x"}`},
	"review_comment.reply": {"a reply"},
}

type column struct {
	name, typ string
	notNull   bool
}

func candidates(table string, c column, checks map[string][]any, i int) []any {
	if v, ok := checks[c.name]; ok {
		return append(append([]any{}, v...), extra[table+"."+c.name]...)
	}
	var out []any
	switch {
	case c.typ == "INTEGER":
		out = []any{0, 1, 2, i, int64(1_700_000_000_000 + i), int64(1) << 62}
	case c.typ == "REAL":
		out = []any{1.5, -0.0, 1e300}
	case c.typ == "BLOB":
		out = []any{[]byte{0, 1, 2, 255, byte(i)}, []byte{}}
	case strings.HasSuffix(c.name, "_json") || c.name == "data":
		out = []any{`{}`, `[]`, `{"k":"héllo 猫 🐈","n":1.5}`}
	default:
		out = []any{fmt.Sprintf("v%d", i), fmt.Sprintf("héllo 猫 🐈 %d", i), "", fmt.Sprintf("it's \"q\"\n%%_%d", i)}
	}
	out = append(out, extra[table+"."+c.name]...)
	if !c.notNull {
		out = append(out, nil)
	}
	return out
}

// seed inserts rows into every table, searching values until the table's own constraints accept
// them, parents before children.
func seed(db *sql.DB) error {
	tables, err := tableNames(db)
	if err != nil {
		return err
	}
	rng := rand.New(rand.NewPCG(1, 2))
	done := map[string]bool{"schema_version": true}
	var order []string
	parents := map[string][]string{}
	for _, t := range tables {
		fks, err := strs(db, `SELECT DISTINCT "table" FROM pragma_foreign_key_list(?)`, t)
		if err != nil {
			return err
		}
		for _, f := range fks {
			if f[0] != t {
				parents[t] = append(parents[t], f[0])
			}
		}
	}
	for len(done) <= len(tables) {
		progressed := false
		for _, t := range tables {
			ready := !done[t]
			for _, p := range parents[t] {
				ready = ready && done[p]
			}
			if ready {
				order = append(order, t)
				done[t], progressed = true, true
			}
		}
		if !progressed {
			break
		}
	}
	var empty []string
	for _, t := range order {
		n, err := seedTable(db, t, rng)
		if err != nil {
			return err
		}
		if n == 0 {
			empty = append(empty, t)
		}
		fmt.Printf("seeded %s %d\n", t, n)
	}
	if len(empty) > 0 {
		sort.Strings(empty)
		return fmt.Errorf("no row accepted by %v", empty)
	}
	return nil
}

func seedTable(db *sql.DB, t string, rng *rand.Rand) (int, error) {
	info, err := strs(db, `SELECT name, type, "notnull", pk FROM pragma_table_info(?)`, t)
	if err != nil {
		return 0, err
	}
	var cols []column
	for _, r := range info {
		cols = append(cols, column{r[0], strings.ToUpper(r[1]), r[2] == "1" || r[3] != "0"})
	}
	ddl, err := strs(db, `SELECT sql FROM sqlite_master WHERE type='table' AND name=?`, t)
	if err != nil {
		return 0, err
	}
	checks := constraints(ddl[0][0], cols)
	refs, err := references(db, t)
	if err != nil {
		return 0, err
	}

	inserted := 0
	for attempt := 0; attempt < 4000 && inserted < 12; attempt++ {
		vals := map[string]any{}
		for _, c := range cols {
			cand := candidates(t, c, checks, attempt)
			vals[c.name] = cand[rng.IntN(len(cand))]
		}
		for _, ref := range refs {
			if err := ref.pick(db, rng, vals); err != nil {
				return 0, err
			}
		}
		names, marks, args := []string{}, []string{}, []any{}
		for _, c := range cols {
			names = append(names, quote(c.name))
			marks = append(marks, "?")
			args = append(args, vals[c.name])
		}
		_, err := db.Exec("INSERT INTO "+quote(t)+" ("+strings.Join(names, ",")+") VALUES ("+strings.Join(marks, ",")+")", args...)
		if err == nil {
			inserted++
		}
	}
	return inserted, nil
}

func decode(hexed, typ string) (any, error) {
	b, err := hex.DecodeString(hexed)
	if err != nil {
		return nil, err
	}
	switch typ {
	case "integer":
		return strconv.ParseInt(string(b), 10, 64)
	case "blob":
		return b, nil
	case "null":
		return nil, nil
	}
	return string(b), nil
}

// constraints reads the value sets a table's CHECK clauses allow.
func constraints(ddl string, cols []column) map[string][]any {
	checks := map[string][]any{}
	for _, m := range inList.FindAllStringSubmatch(ddl, -1) {
		for _, v := range strings.Split(m[2], ",") {
			v = strings.TrimSpace(v)
			if n, err := strconv.Atoi(v); err == nil {
				checks[m[1]] = append(checks[m[1]], n)
			} else {
				checks[m[1]] = append(checks[m[1]], strings.Trim(v, "'"))
			}
		}
	}
	for _, m := range equals.FindAllStringSubmatch(ddl, -1) {
		checks[m[1]] = []any{m[2]}
	}
	for _, m := range jsonValid.FindAllStringSubmatch(ddl, -1) {
		checks[m[1]] = []any{`{}`, `[]`, `{"k":"héllo 猫 🐈","n":1.5}`}
		for _, c := range cols {
			if c.name == m[1] && !c.notNull {
				checks[m[1]] = append(checks[m[1]], nil)
			}
		}
	}
	return checks
}

// reference is one foreign key: the columns that must name a parent row together.
type reference struct {
	parent   string
	from, to []string
}

func references(db *sql.DB, t string) ([]*reference, error) {
	fks, err := strs(db, `SELECT id, "table", "from", "to" FROM pragma_foreign_key_list(?) ORDER BY id, seq`, t)
	if err != nil {
		return nil, err
	}
	var out []*reference
	last := ""
	for _, f := range fks {
		if f[0] != last {
			out, last = append(out, &reference{parent: f[1]}), f[0]
		}
		to := "rowid"
		if f[3] != "" {
			to = quote(f[3])
		}
		r := out[len(out)-1]
		r.from, r.to = append(r.from, f[2]), append(r.to, to)
	}
	return out, nil
}

// pick fills the key's columns from one parent row, or with NULL one time in eight.
func (r *reference) pick(db *sql.DB, rng *rand.Rand, vals map[string]any) error {
	sel := make([]string, len(r.to))
	for i, to := range r.to {
		sel[i] = "hex(" + to + "),typeof(" + to + ")"
	}
	rows, err := strs(db, "SELECT "+strings.Join(sel, ",")+" FROM "+quote(r.parent)+" ORDER BY random() LIMIT 1")
	if err != nil {
		return err
	}
	for i, from := range r.from {
		if len(rows) == 0 || rng.IntN(8) == 0 {
			vals[from] = nil
			continue
		}
		v, err := decode(rows[0][2*i], rows[0][2*i+1])
		if err != nil {
			return err
		}
		vals[from] = v
	}
	return nil
}
