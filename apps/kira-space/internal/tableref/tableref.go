// Package tableref models the per-connection MCP table allow list: entry strings, match set and
// tree-path mapping; pure, shared by connfiles, adapters, dbmcp and the bridge.
package tableref

import (
	"errors"
	"fmt"
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Ref is one table, view or collection, qualified for its kind; unused levels are "".
type Ref struct{ Database, Schema, Name string }

// Levels is how many parts an entry has for kind: 3 postgres; 2 mysql, mariadb, clickhouse,
// mongodb; 1 sqlite; 0 when no list applies.
func Levels(kind string) int {
	switch kind {
	case "postgres":
		return 3
	case "mysql", "mariadb", "clickhouse", "mongodb":
		return 2
	case "sqlite":
		return 1
	}
	return 0
}

func Applies(kind string) bool { return Levels(kind) > 0 }

func (r Ref) parts(kind string) []string {
	switch Levels(kind) {
	case 3:
		return []string{r.Database, r.Schema, r.Name}
	case 2:
		return []string{r.Database, r.Name}
	case 1:
		return []string{r.Name}
	}
	return nil
}

func fromParts(kind string, p []string) Ref {
	switch Levels(kind) {
	case 3:
		return Ref{Database: p[0], Schema: p[1], Name: p[2]}
	case 2:
		return Ref{Database: p[0], Name: p[1]}
	}
	return Ref{Name: p[0]}
}

func needsQuote(seg string) bool {
	return strings.ContainsAny(seg, `."`) || seg != strings.TrimSpace(seg)
}

func quote(seg string) string {
	if !needsQuote(seg) {
		return seg
	}
	return `"` + strings.ReplaceAll(seg, `"`, `""`) + `"`
}

// Format writes the canonical entry, quoting only where Parse needs it.
func Format(kind string, r Ref) string {
	parts := r.parts(kind)
	for i, p := range parts {
		parts[i] = quote(p)
	}
	return strings.Join(parts, ".")
}

// scanQuoted reads a quoted segment from its opening quote; returns the text and the next index.
func scanQuoted(rs []rune, i int) (string, int, error) {
	var b strings.Builder
	i++
	for i < len(rs) {
		if rs[i] != '"' {
			b.WriteRune(rs[i])
			i++
			continue
		}
		if i+1 < len(rs) && rs[i+1] == '"' {
			b.WriteRune('"')
			i += 2
			continue
		}
		i++
		if i < len(rs) && rs[i] != '.' {
			return "", 0, errors.New("text after closing quote")
		}
		return b.String(), i, nil
	}
	return "", 0, errors.New("unterminated quote")
}

// scanBare reads an unquoted segment up to the next '.'; returns the text and the next index.
func scanBare(rs []rune, i int) (string, int, error) {
	start := i
	for i < len(rs) && rs[i] != '.' {
		if rs[i] == '"' {
			return "", 0, errors.New("quote inside unquoted part")
		}
		i++
	}
	seg := string(rs[start:i])
	if seg != strings.TrimSpace(seg) {
		return "", 0, errors.New("leading or trailing space needs quotes")
	}
	return seg, i, nil
}

// Parse reads one entry; quoted segments may hold '.', doubled '"' and spaces.
func Parse(kind, entry string) (Ref, error) {
	want := Levels(kind)
	if want == 0 {
		return Ref{}, fmt.Errorf("table list does not apply to %q", kind)
	}
	parts, err := splitParts(entry)
	if err != nil {
		return Ref{}, err
	}
	if len(parts) != want {
		return Ref{}, fmt.Errorf("want %d parts for %s, got %d", want, kind, len(parts))
	}
	return fromParts(kind, parts), nil
}

func splitParts(entry string) ([]string, error) {
	var parts []string
	rs := []rune(entry)
	for i := 0; ; i++ { // i++ skips the '.'
		var seg string
		var err error
		if i < len(rs) && rs[i] == '"' {
			seg, i, err = scanQuoted(rs, i)
		} else {
			seg, i, err = scanBare(rs, i)
		}
		if err != nil {
			return nil, err
		}
		if seg == "" {
			return nil, errors.New("empty part")
		}
		parts = append(parts, seg)
		if i >= len(rs) {
			return parts, nil
		}
	}
}

type ColumnRef struct {
	Ref
	Column string
}

func FormatColumn(kind string, c ColumnRef) string {
	t := Format(kind, c.Ref)
	if t == "" {
		return quote(c.Column)
	}
	return t + "." + quote(c.Column)
}

func ParseColumn(kind, entry string) (ColumnRef, error) {
	want := Levels(kind)
	if want == 0 {
		return ColumnRef{}, fmt.Errorf("table list does not apply to %q", kind)
	}
	parts, err := splitParts(entry)
	if err != nil {
		return ColumnRef{}, err
	}
	if len(parts) != want+1 {
		return ColumnRef{}, fmt.Errorf("want %d parts for %s, got %d", want+1, kind, len(parts))
	}
	return ColumnRef{Ref: fromParts(kind, parts[:want]), Column: parts[want]}, nil
}

func ColumnKey(kind string, c ColumnRef) string {
	k := FormatColumn(kind, c)
	if kind == "sqlite" {
		return asciiLower(k)
	}
	return k
}

func asciiLower(s string) string {
	return strings.Map(func(r rune) rune {
		if r >= 'A' && r <= 'Z' {
			return r + 'a' - 'A'
		}
		return r
	}, s)
}

func Key(kind string, r Ref) string {
	k := Format(kind, r)
	if kind == "sqlite" {
		return asciiLower(k)
	}
	return k
}

func nameKey(kind, name string) string {
	if kind == "sqlite" {
		return asciiLower(name)
	}
	return name
}

type Set struct {
	kind    string
	keys    map[string]bool
	names   map[string]bool
	entries []string
}

// NewSet parses entries; nil means all (returns nil, nil), an empty non-nil slice is the empty
// list.
func NewSet(kind string, entries []string) (*Set, error) {
	if entries == nil {
		return nil, nil
	}
	s := &Set{kind: kind, keys: map[string]bool{}, names: map[string]bool{}}
	for i, e := range entries {
		r, err := Parse(kind, e)
		if err != nil {
			return nil, fmt.Errorf("entry %d: %w", i, err)
		}
		k := Key(kind, r)
		if s.keys[k] {
			continue
		}
		s.keys[k] = true
		s.names[nameKey(kind, r.Name)] = true
		s.entries = append(s.entries, Format(kind, r))
	}
	sort.Strings(s.entries)
	return s, nil
}

func (s *Set) Allows(r Ref) bool {
	if s == nil {
		return true
	}
	return s.keys[Key(s.kind, r)]
}

// AllowsName reports whether any entry has this name part; a nil set allows all.
func (s *Set) AllowsName(name string) bool {
	if s == nil {
		return true
	}
	return s.names[nameKey(s.kind, name)]
}

func (s *Set) Entries() []string {
	if s == nil {
		return nil
	}
	return s.entries
}

var relationKinds = map[string]bool{"table": true, "view": true, "matview": true}

func IsRelationKind(nodeKind string) bool { return relationKinds[nodeKind] || nodeKind == "collection" }

// FromPath maps a tree path to the relation it is or sits under; ok is false when it names none.
func FromPath(kind string, segs []model.PathSegment) (r Ref, ok bool) {
	switch kind {
	case "postgres":
		if len(segs) >= 3 && segs[0].Kind == "database" && segs[1].Kind == "schema" && relationKinds[segs[2].Kind] {
			return Ref{Database: segs[0].Name, Schema: segs[1].Name, Name: segs[2].Name}, true
		}
	case "mysql", "mariadb", "clickhouse":
		if len(segs) >= 2 && segs[0].Kind == "database" && relationKinds[segs[1].Kind] {
			return Ref{Database: segs[0].Name, Name: segs[1].Name}, true
		}
	case "mongodb":
		if len(segs) >= 2 && segs[0].Kind == "database" && segs[1].Kind == "collection" {
			return Ref{Database: segs[0].Name, Name: segs[1].Name}, true
		}
	case "sqlite":
		if len(segs) >= 2 && segs[0].Kind == "database" && segs[0].Name == "main" && relationKinds[segs[1].Kind] {
			return Ref{Name: segs[1].Name}, true
		}
	}
	return Ref{}, false
}
