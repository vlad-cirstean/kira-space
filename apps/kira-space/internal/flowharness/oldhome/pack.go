// Package oldhome reads the homes that released versions wrote, and compares a home before and
// after an upgrade. It imports nothing of the app, so it outlives the Go core.
package oldhome

import (
	"archive/tar"
	"bytes"
	"compress/gzip"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"os"
	"path"
	"path/filepath"
	"regexp"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/rig"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

const (
	// HomesDir holds the packed homes, below the repository root.
	HomesDir = "apps/kira-space/internal/flows/upgradeflow/testdata/homes"
	// Placeholder stands for the folder a home was made in.
	Placeholder = "@KIRA_ROOT@"

	manifestName = "manifest.json"
	// maxFile is far above any file of a packed home.
	maxFile = 32 << 20
)

// Tags are the released versions a home exists for, oldest first.
var Tags = []string{
	"v0.3.40", "v0.4.0", "v0.4.1", "v0.4.2", "v0.4.3", "v0.4.4", "v0.4.5", "v0.4.6", "v0.4.7", "v0.4.9",
}

// Manifest describes one packed home.
type Manifest struct {
	Tag    string `json:"tag"`
	Commit string `json:"commit"`
	// Versions is the schema version per database file.
	Versions map[string]int `json:"versions"`
	Rows     map[string]int `json:"rows"`
	// SQLTables hold rows the seed wrote by plain SQL, beside or instead of the app's own.
	SQLTables []string `json:"sqlTables"`
	// PathFiles are the files that hold the placeholder.
	PathFiles []string `json:"pathFiles"`
	// TimeColumns are "table.column" of Unix milliseconds that Unpack moves to the present.
	TimeColumns []string `json:"timeColumns"`
	MadeAtMs    int64    `json:"madeAtMs"`
}

var timeColumn = regexp.MustCompile(`(^at|_at|_ms)$`)

// IsTimeColumn reports whether a column holds a moment; durations end in _ms too.
func IsTimeColumn(name string) bool {
	return timeColumn.MatchString(name) && name != "duration_ms" && name != "elapsed_ms"
}

// Entry is one file of a packed home, by its slash separated path.
type Entry struct {
	Name string
	Mode fs.FileMode
	Data []byte
}

// Write packs m and entries as a gzipped tar. Equal input gives equal bytes.
func Write(w io.Writer, m Manifest, entries []Entry) error {
	doc, err := json.MarshalIndent(m, "", "  ")
	if err != nil {
		return err
	}
	entries = append([]Entry{{Name: manifestName, Mode: 0o644, Data: append(doc, '\n')}}, entries...)
	slices.SortStableFunc(entries[1:], func(a, b Entry) int { return strings.Compare(a.Name, b.Name) })
	zw, err := gzip.NewWriterLevel(w, gzip.BestCompression)
	if err != nil {
		return err
	}
	tw := tar.NewWriter(zw)
	for _, e := range entries {
		h := &tar.Header{Name: e.Name, Mode: int64(e.Mode.Perm()), Size: int64(len(e.Data)), Typeflag: tar.TypeReg, Format: tar.FormatPAX}
		if err := tw.WriteHeader(h); err != nil {
			return err
		}
		if _, err := tw.Write(e.Data); err != nil {
			return err
		}
	}
	return errors.Join(tw.Close(), zw.Close())
}

// Load reads a packed home.
func Load(file string) (Manifest, []Entry, error) {
	var m Manifest
	f, err := os.Open(file)
	if err != nil {
		return m, nil, err
	}
	defer func() { _ = f.Close() }()
	zr, err := gzip.NewReader(f)
	if err != nil {
		return m, nil, err
	}
	var entries []Entry
	for r := tar.NewReader(zr); ; {
		h, err := r.Next()
		if errors.Is(err, io.EOF) {
			return m, entries, nil
		}
		if err != nil {
			return m, nil, err
		}
		if h.Typeflag != tar.TypeReg || !filepath.IsLocal(h.Name) || h.Size > maxFile {
			return m, nil, fmt.Errorf("oldhome: %s: refused entry %q", file, h.Name)
		}
		b, err := io.ReadAll(io.LimitReader(r, maxFile))
		if err != nil {
			return m, nil, err
		}
		if h.Name == manifestName {
			if err := json.Unmarshal(b, &m); err != nil {
				return m, nil, err
			}
			continue
		}
		entries = append(entries, Entry{Name: h.Name, Mode: fs.FileMode(h.Mode).Perm(), Data: b})
	}
}

// RepoRoot is the checkout the calling process runs in.
func RepoRoot() (string, error) {
	dir, err := os.Getwd()
	if err != nil {
		return "", err
	}
	for {
		if _, err := os.Stat(filepath.Join(dir, "go.mod")); err == nil {
			return dir, nil
		}
		parent := filepath.Dir(dir)
		if parent == dir {
			return "", errors.New("oldhome: no go.mod above the working directory")
		}
		dir = parent
	}
}

// File is the packed home of tag.
func File(tag string) (string, error) {
	root, err := RepoRoot()
	if err != nil {
		return "", err
	}
	return filepath.Join(root, HomesDir, tag+".tar.gz"), nil
}

// Dirs are where a home is unpacked: Root replaces the placeholder, Space, User and Work take the
// app home, the user's home and the repositories.
type Dirs struct{ Root, Space, User, Work string }

// Home is one unpacked home.
type Home struct {
	Dirs
	Manifest Manifest
	// Snapshot is the app home as unpacked, for a start on it.
	Snapshot *rig.Snapshot
}

// Unpack writes the home of tag into d, replacing Space and keeping files User already has, and
// moves its times to the present.
func Unpack(t testing.TB, tag string, d Dirs) *Home {
	t.Helper()
	file, err := File(tag)
	if err != nil {
		t.Fatal(err)
	}
	m, err := Extract(file, d, time.Now())
	if err != nil {
		t.Fatalf("unpack %s: %v", tag, err)
	}
	return &Home{Dirs: d, Manifest: m, Snapshot: rig.TakeSnapshot(t, d.Space)}
}

// Extract is Unpack without a test.
func Extract(file string, d Dirs, now time.Time) (Manifest, error) {
	m, entries, err := Load(file)
	if err != nil {
		return m, err
	}
	if err := os.RemoveAll(d.Space); err != nil {
		return m, err
	}
	for _, e := range entries {
		top, rest, _ := strings.Cut(e.Name, "/")
		base := map[string]string{"space": d.Space, "home": d.User, "work": d.Work}[top]
		if base == "" || rest == "" {
			return m, fmt.Errorf("oldhome: %s: entry %q has no place", file, e.Name)
		}
		p := filepath.Join(base, filepath.FromSlash(rest))
		if top == "home" {
			if _, err := os.Lstat(p); err == nil {
				continue
			}
		}
		data := e.Data
		if slices.Contains(m.PathFiles, e.Name) {
			data = bytes.ReplaceAll(data, []byte(Placeholder), []byte(d.Root))
		}
		if err := os.MkdirAll(filepath.Dir(p), 0o700); err != nil {
			return m, err
		}
		// Git keeps its objects read only.
		_ = os.Remove(p)
		if err := os.WriteFile(p, data, e.Mode); err != nil {
			return m, err
		}
	}
	shift := now.UnixMilli() - m.MadeAtMs
	for db := range m.Versions {
		if err := settle(filepath.Join(d.Space, db), d.Root, m.TimeColumns, shift); err != nil {
			return m, fmt.Errorf("oldhome: %s: %w", db, err)
		}
	}
	return m, nil
}

// settle puts root into the text columns of one database and moves its times by shift.
func settle(file, root string, times []string, shift int64) (err error) {
	db, err := sqlitex.Open(file)
	if err != nil {
		return err
	}
	defer func() { err = errors.Join(err, db.Close()) }()
	columns, err := tableColumns(db)
	if err != nil {
		return err
	}
	// The rows are consistent; only the order of the updates would break a reference.
	if _, err := db.Exec(`PRAGMA foreign_keys = OFF`); err != nil {
		return err
	}
	for table, cols := range columns {
		for _, c := range cols {
			q := fmt.Sprintf(`UPDATE %q SET %q = replace(%q, ?, ?) WHERE typeof(%q) = 'text' AND instr(%q, ?) > 0`, table, c.name, c.name, c.name, c.name)
			if _, err := db.Exec(q, Placeholder, root, Placeholder); err != nil {
				return fmt.Errorf("%s.%s: %w", table, c.name, err)
			}
			if !slices.Contains(times, table+"."+c.name) {
				continue
			}
			// Small values are a "never".
			q = fmt.Sprintf(`UPDATE %q SET %q = %q + ? WHERE %q > 100000000000`, table, c.name, c.name, c.name)
			if _, err := db.Exec(q, shift); err != nil {
				return fmt.Errorf("%s.%s: %w", table, c.name, err)
			}
		}
	}
	_, err = db.Exec(`PRAGMA wal_checkpoint(TRUNCATE)`)
	return err
}

// privatePath matches a folder of a person or a machine; one below the placeholder is the home's
// own.
var privatePath = regexp.MustCompile(`(` + Placeholder + `)?(/root\b|/Users/|/home/)`)

// Private lists what in data names a person or the machine that made the home. host is that
// machine's name, "" to skip it.
func Private(name string, data []byte, host string) []string {
	var out []string
	for _, m := range privatePath.FindAllSubmatch(data, -1) {
		if len(m[1]) == 0 {
			out = append(out, fmt.Sprintf("%s holds %q", path.Clean(name), m[2]))
		}
	}
	if host != "" && regexp.MustCompile(`(^|[^0-9A-Za-z_-])`+regexp.QuoteMeta(host)+`($|[^0-9A-Za-z_-])`).Match(data) {
		out = append(out, fmt.Sprintf("%s holds the host name", path.Clean(name)))
	}
	return out
}
