// Package maskreview is masking's column review state: live columns no rule covers and the user has
// not reviewed.
package maskreview

import (
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/tableref"
)

// Applies reports whether column review exists for kind; kinds without fixed columns are skipped.
func Applies(kind string) bool {
	switch kind {
	case "postgres", "mysql", "mariadb", "clickhouse", "sqlite":
		return true
	}
	return false
}

// LiveColumn is one column of the live schema.
type LiveColumn struct {
	Ref          tableref.ColumnRef
	DataType     string
	RelationKind string // table, view, matview
}

// Covered reports whether col is masked by a rule (any table, case-insensitive name) or reviewed as
// clear.
func Covered(kind string, col tableref.ColumnRef, rules []model.MaskRule, reviewed map[string]bool) bool {
	for _, r := range rules {
		if strings.EqualFold(strings.TrimSpace(r.ColumnName), col.Column) {
			return true
		}
	}
	return reviewed[tableref.ColumnKey(kind, col)]
}

// ReviewedKeys parses reviewed entries into Covered's key set, dropping any that fail to parse for
// kind.
func ReviewedKeys(kind string, entries []string) map[string]bool {
	out := make(map[string]bool, len(entries))
	for _, e := range entries {
		if c, err := tableref.ParseColumn(kind, e); err == nil {
			out[tableref.ColumnKey(kind, c)] = true
		}
	}
	return out
}

// Evaluation is the diff of the live columns against rules and the reviewed set.
type Evaluation struct {
	// Pending is the canonical refs of columns not covered, sorted.
	Pending []string
	// Names is the lowercased column names of Pending.
	Names map[string]bool
}

// Evaluate computes the pending columns among live. tables restricts them to the allow list; nil
// allows every table.
func Evaluate(kind string, live []LiveColumn, rules []model.MaskRule, reviewed map[string]bool, tables *tableref.Set) Evaluation {
	out := Evaluation{Pending: []string{}, Names: map[string]bool{}}
	for _, c := range live {
		if !tables.Allows(c.Ref.Ref) || Covered(kind, c.Ref, rules, reviewed) {
			continue
		}
		out.Pending = append(out.Pending, tableref.FormatColumn(kind, c.Ref))
		out.Names[strings.ToLower(c.Ref.Column)] = true
	}
	sort.Strings(out.Pending)
	return out
}
