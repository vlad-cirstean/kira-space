package maskreview

import (
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/tableref"
)

// Known maps relations to one check's live columns; a result column outside them is an alias or
// new.
type Known struct {
	kind    string
	byTable map[string]map[string]bool
	names   map[string]bool
	// aliases holds names a refresh left unmatched, per statement scope, until the next full check
	// replaces them.
	aliases map[string]bool
}

// Rescan is Recheck's need: the statement's relations and unvouched result columns; Parsed is false
// if relations are unknown.
type Rescan struct {
	Tables []tableref.Ref
	Parsed bool
	Names  []string
}

// columnKey folds case only where the engine does: Postgres and ClickHouse columns differing in
// case differ.
func columnKey(kind, name string) string {
	switch kind {
	case "mysql", "mariadb", "sqlite":
		return strings.ToLower(name)
	}
	return name
}

// NewKnown indexes live columns by relation.
func NewKnown(kind string, live []LiveColumn) *Known {
	k := &Known{kind: kind, byTable: map[string]map[string]bool{}, names: map[string]bool{}, aliases: map[string]bool{}}
	for _, c := range live {
		key, col := tableref.Key(kind, c.Ref.Ref), columnKey(kind, c.Ref.Column)
		if k.byTable[key] == nil {
			k.byTable[key] = map[string]bool{}
		}
		k.byTable[key][col] = true
		k.names[col] = true
	}
	return k
}

func (k *Known) scopeKey(tables []tableref.Ref, parsed bool) string {
	if !parsed {
		return "?"
	}
	keys := make([]string, len(tables))
	for i, r := range tables {
		keys[i] = tableref.Key(k.kind, r)
	}
	sort.Strings(keys)
	return strings.Join(keys, "\x00")
}

func (k *Known) settled(tables []tableref.Ref, parsed bool, col string) bool {
	if !parsed {
		return k.names[col]
	}
	if len(tables) == 0 {
		return true
	}
	for _, r := range tables {
		if k.byTable[tableref.Key(k.kind, r)][col] {
			return true
		}
	}
	return false
}

// Unsettled returns result columns matching no relation column or remembered alias; unparsed
// statements use every relation.
func (k *Known) Unsettled(tables []tableref.Ref, parsed bool, names []string) []string {
	scope := k.scopeKey(tables, parsed)
	var out []string
	for _, n := range names {
		col := columnKey(k.kind, n)
		if !k.aliases[scope+"\x01"+col] && !k.settled(tables, parsed, col) {
			out = append(out, n)
		}
	}
	return out
}

// carry keeps old's aliases and req's that still match no column.
func (k *Known) carry(old *Known, req Rescan) *Known {
	next := *k
	next.aliases = map[string]bool{}
	if old != nil {
		for a := range old.aliases {
			next.aliases[a] = true
		}
	}
	scope := k.scopeKey(req.Tables, req.Parsed)
	for _, n := range k.Unsettled(req.Tables, req.Parsed, req.Names) {
		next.aliases[scope+"\x01"+columnKey(k.kind, n)] = true
	}
	return &next
}
