package dbmcp

import (
	"encoding/json"
	"fmt"
	"regexp"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

const maskedIDPagingNote = "_id may hold a masked field, so pages have no order: documents can repeat or be skipped across pages"

// docRules checks dotted field paths: a MongoDB collection has no columns to check names against.
type docRules struct {
	relation string
	mk       maskset
}

func pathContains(outer, inner string) bool {
	return inner == outer || strings.HasPrefix(inner, outer+".")
}

// checkPaths refuses a malformed path, and two paths where one contains the other.
func checkPaths(arg string, paths []string) string {
	for i, path := range paths {
		if err := adapters.CheckFieldPath(path); err != nil {
			return fmt.Sprintf("%s[%d]: %q is not a dotted field path (no empty or $ segment, no NUL)", arg, i, path)
		}
		for _, other := range paths[:i] {
			if pathContains(other, path) || pathContains(path, other) {
				return fmt.Sprintf("%s: %q and %q overlap; name one of them", arg, other, path)
			}
		}
	}
	return ""
}

// project sends requested as the projection; none reads whole documents. Masking runs on the
// result, so a masked field may be named.
func (r docRules) project(p *browsePlan, requested []string) string {
	p.projection = requested
	return checkPaths("columns", requested)
}

// filter allows only null tests on a masked field, and nothing on a path that goes into one.
func (r docRules) filter(p *browsePlan, filters []browseFilter) string {
	for i, f := range filters {
		if err := adapters.CheckFieldPath(f.Column); err != nil {
			return fmt.Sprintf("filters[%d].column %q is not a dotted field path (no empty or $ segment, no NUL)", i, f.Column)
		}
		masked, below := r.mk.PathUse(f.Column)
		if below {
			return fmt.Sprintf("field %s on %s is inside a masked field; browse_table cannot filter on it.", f.Column, r.relation)
		}
		if masked && !isNullTest(f.Op) {
			return fmt.Sprintf("field %s on %s is masked; browse_table filters it only with isNull or notNull. A comparison would let documents chosen by value reveal it.", f.Column, r.relation)
		}
		p.conditions = append(p.conditions, conditionOf(f))
	}
	return ""
}

// order allows only _id on a masked connection: sorting by an object field would show the order of
// masked fields inside it, and no schema tells which fields are objects.
func (r docRules) order(p *browsePlan, order []browseOrder) string {
	if len(order) == 0 {
		return ""
	}
	paths := make([]string, len(order))
	terms := make([]model.SortTerm, len(order))
	for i, o := range order {
		paths[i] = o.Column
		terms[i] = model.SortTerm{Column: o.Column, Direction: o.Direction}
		switch {
		case r.mk.Empty():
		case o.Column != "_id":
			return fmt.Sprintf("field %s on %s cannot be sorted on: a connection with masking sorts MongoDB documents by _id only.", o.Column, r.relation)
		case r.idMayHoldMasked():
			return fmt.Sprintf("_id on %s may hold a masked field and cannot be sorted on; the order would reveal its values' order.", r.relation)
		}
	}
	if msg := checkPaths("order", paths); msg != "" {
		return msg
	}
	p.sort = &model.SortSpec{Kind: "structured", Terms: terms}
	return ""
}

// idMayHoldMasked: _id can be a document, and with no schema a plain rule may name a field in it.
func (r docRules) idMayHoldMasked() bool { return r.mk.Holds("_id") || r.mk.HasPlain() }

// stabilize ends the order in _id, which is unique; an _id that may be masked leaves the read
// unordered.
func (r docRules) stabilize(p *browsePlan) {
	if r.idMayHoldMasked() {
		p.noImplicitOrder = true
		p.pagingNote = maskedIDPagingNote
		return
	}
	dir := "asc"
	var terms []model.SortTerm
	if p.sort != nil {
		terms = p.sort.Terms
		dir = terms[len(terms)-1].Direction
	}
	p.stable = true
	for _, t := range terms {
		if t.Column == "_id" {
			return
		}
	}
	p.sort = &model.SortSpec{Kind: "structured", Terms: append(terms, model.SortTerm{Column: "_id", Direction: dir})}
}

var plainCollectionName = regexp.MustCompile(`^[A-Za-z_][A-Za-z0-9_]*$`)

func jsonText(v any) string {
	var b strings.Builder
	enc := json.NewEncoder(&b)
	// The approver reads this text, so <, > and & stay as typed.
	enc.SetEscapeHTML(false)
	if err := enc.Encode(v); err != nil {
		return "null"
	}
	return strings.TrimSuffix(b.String(), "\n")
}

// mongoPreview is the display-only find() the approval and history see. Every name and value is a
// JSON string, so none can end its quotes early.
func (p browsePlan) mongoPreview() string {
	target := "db." + p.collection
	if !plainCollectionName.MatchString(p.collection) {
		target = "db.getCollection(" + jsonText(p.collection) + ")"
	}
	clauses := make([]string, len(p.conditions))
	for i, c := range p.conditions {
		clauses[i] = mongoClausePreview(c)
	}
	filter := "{}"
	switch {
	case len(clauses) == 1:
		filter = clauses[0]
	case len(clauses) > 1:
		filter = `{"$and":[` + strings.Join(clauses, ",") + "]}"
	}
	if p.count {
		return target + ".countDocuments(" + filter + ")"
	}
	args := filter
	if len(p.projection) > 0 {
		fields := make([]string, len(p.projection))
		for i, f := range p.projection {
			fields[i] = jsonText(f) + ":1"
		}
		args += ",{" + strings.Join(fields, ",") + "}"
	}
	out := target + ".find(" + args + ")"
	if p.sort != nil {
		terms := make([]string, len(p.sort.Terms))
		for i, t := range p.sort.Terms {
			d := ":1"
			if t.Direction == "desc" {
				d = ":-1"
			}
			terms[i] = jsonText(t.Column) + d
		}
		out += ".sort({" + strings.Join(terms, ",") + "})"
	}
	return out + ".skip(" + strconv.Itoa(p.offset) + ").limit(" + strconv.Itoa(p.limit) + ")"
}

func mongoClausePreview(c model.Condition) string {
	field := func(value string) string { return "{" + jsonText(c.Column) + ":" + value + "}" }
	op := func(name, value string) string { return field(`{"` + name + `":` + value + "}") }
	switch c.Op {
	case model.CondIsNull:
		return field("null")
	case model.CondNotNull:
		return op("$ne", "null")
	case model.CondEq:
		return field(jsonText(c.Values[0]))
	case model.CondIn:
		return op("$in", jsonText(c.Values))
	case model.CondLike:
		// Runs as a regular expression; MongoDB has no $like operator.
		return op("like", jsonText(c.Values[0]))
	}
	return op("$"+c.Op, jsonText(c.Values[0]))
}
