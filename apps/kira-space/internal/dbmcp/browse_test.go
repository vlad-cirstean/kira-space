package dbmcp

import (
	"encoding/json"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mask"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

func browseMeta(kind string, cols ...string) model.ObjectMeta {
	m := model.ObjectMeta{Kind: kind}
	for _, c := range cols {
		m.Columns = append(m.Columns, model.ColumnMeta{Name: c})
	}
	return m
}

func scalar(v any) *browseScalar { return &browseScalar{v: v} }

// planBrowse decides what masked and withheld columns may do: projection, filter and order.
func TestPlanBrowseMaskingRules(t *testing.T) {
	summary := model.ConnectionSummary{Kind: "postgres"}
	sh := browseShape{limit: 50, relation: `"app"."customers"`}
	meta := browseMeta("table", "id", "email", "note", "ssn")
	masked := maskset{Set: mask.Set{Rules: map[string]mask.Rule{"email": {Kind: mask.KindRedact}}}}
	withheld := maskset{withheld: map[string]bool{"ssn": true}}
	both := maskset{Set: masked.Set, withheld: withheld.withheld}
	nested := browseMeta("table", "id", "doc")
	nested.Columns[1].Nested = true
	nestedKey := browseMeta("table", "doc", "note")
	nestedKey.Columns[0].Nested = true
	nestedKey.PrimaryKey = []string{"doc"}

	cases := []struct {
		name    string
		meta    model.ObjectMeta
		args    browseTableArgs
		mk      maskset
		refusal string
		check   func(t *testing.T, p browsePlan)
	}{
		{name: "plain", meta: meta, mk: maskset{}, check: func(t *testing.T, p browsePlan) {
			if len(p.projection) != 4 {
				t.Fatalf("projection %v", p.projection)
			}
		}},
		{name: "withheld column left out and named", meta: meta, mk: withheld, check: func(t *testing.T, p browsePlan) {
			if len(p.projection) != 3 || len(p.withheld) != 1 || p.withheld[0] != "ssn" {
				t.Fatalf("projection %v withheld %v", p.projection, p.withheld)
			}
		}},
		{name: "every requested column withheld", meta: meta, args: browseTableArgs{Columns: []string{"ssn"}}, mk: withheld, refusal: "every requested column"},
		{name: "unknown column lists the table's", meta: meta, args: browseTableArgs{Columns: []string{"nope"}}, refusal: "Columns: id, email, note, ssn"},
		{name: "case differs from catalog", meta: meta, args: browseTableArgs{Columns: []string{"ID"}}, refusal: "not on"},
		{name: "duplicate column", meta: meta, args: browseTableArgs{Columns: []string{"id", "id"}}, refusal: "twice"},
		{name: "masked eq refused", meta: meta, args: browseTableArgs{Filters: []browseFilter{{Column: "email", Op: "eq", Value: scalar("a")}}}, mk: masked, refusal: "is masked"},
		{name: "masked like refused", meta: meta, args: browseTableArgs{Filters: []browseFilter{{Column: "email", Op: "like", Value: scalar("a%")}}}, mk: masked, refusal: "is masked"},
		{name: "masked in refused", meta: meta, args: browseTableArgs{Filters: []browseFilter{{Column: "email", Op: "in", Values: []browseScalar{*scalar("a")}}}}, mk: masked, refusal: "is masked"},
		{name: "masked isNull allowed", meta: meta, args: browseTableArgs{Filters: []browseFilter{{Column: "email", Op: "isNull"}}}, mk: masked, check: func(t *testing.T, p browsePlan) {
			if len(p.conditions) != 1 || p.conditions[0].Op != "isNull" {
				t.Fatalf("conditions %v", p.conditions)
			}
		}},
		{name: "masked order refused", meta: meta, args: browseTableArgs{Order: []browseOrder{{Column: "email", Direction: "asc"}}}, mk: masked, refusal: "cannot be sorted on"},
		{name: "withheld filter refused", meta: meta, args: browseTableArgs{Filters: []browseFilter{{Column: "ssn", Op: "isNull"}}}, mk: withheld, refusal: "not reviewed"},
		{name: "withheld order refused", meta: meta, args: browseTableArgs{Order: []browseOrder{{Column: "ssn", Direction: "asc"}}}, mk: withheld, refusal: "not reviewed"},
		{name: "unmasked column filters and sorts", meta: meta, args: browseTableArgs{
			Filters: []browseFilter{{Column: "note", Op: "eq", Value: scalar("x")}},
			Order:   []browseOrder{{Column: "id", Direction: "desc"}},
		}, mk: both, check: func(t *testing.T, p browsePlan) {
			if p.sort == nil || len(p.conditions) != 1 {
				t.Fatalf("plan %+v", p)
			}
		}},
		{name: "nested column left out under masking", meta: nested, mk: masked, check: func(t *testing.T, p browsePlan) {
			if len(p.projection) != 1 || len(p.nested) != 1 || !p.noImplicitOrder {
				t.Fatalf("plan %+v", p)
			}
		}},
		{name: "nested column kept without masking", meta: nested, mk: maskset{}, check: func(t *testing.T, p browsePlan) {
			if len(p.projection) != 2 || p.noImplicitOrder {
				t.Fatalf("plan %+v", p)
			}
		}},
		{name: "nested column refused by name", meta: nested, args: browseTableArgs{Columns: []string{"doc"}}, mk: masked, refusal: "nested values"},
		{name: "nested comparison refused", meta: nested, args: browseTableArgs{Filters: []browseFilter{{Column: "doc", Op: "eq", Value: scalar("a")}}}, mk: masked, refusal: "nested values"},
		{name: "nested order refused", meta: nested, args: browseTableArgs{Order: []browseOrder{{Column: "doc", Direction: "asc"}}}, mk: masked, refusal: "nested values"},
		{name: "nested key is not ordered by", meta: nestedKey, mk: masked, check: func(t *testing.T, p browsePlan) {
			if p.sort != nil || p.stable || !p.noImplicitOrder {
				t.Fatalf("plan %+v", p)
			}
		}},
		{name: "view refused under masking", meta: browseMeta("view", "id"), mk: masked, refusal: "base tables only"},
		{name: "view allowed without masking", meta: browseMeta("view", "id"), mk: maskset{}},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			p, refusal := planBrowse(summary, sh, tc.meta, tc.args, tc.mk)
			if tc.refusal != "" {
				if !strings.Contains(refusal, tc.refusal) {
					t.Fatalf("refusal %q, want %q", refusal, tc.refusal)
				}
				return
			}
			if refusal != "" {
				t.Fatalf("unexpected refusal %q", refusal)
			}
			if tc.check != nil {
				tc.check(t, p)
			}
		})
	}
}

// A unique index keys the order only when full and every column is NOT NULL in the catalog.
func TestBrowseKeyColumnsIndexes(t *testing.T) {
	summary := model.ConnectionSummary{Kind: "postgres"}
	sh := browseShape{limit: 50, relation: `"app"."customers"`}
	cases := []struct {
		name    string
		index   model.IndexMeta
		stable  bool
		sortLen int
	}{
		{name: "expression index", index: model.IndexMeta{Name: "ix", Columns: []string{"lower(email)"}, Unique: true}},
		{name: "quoted identifier", index: model.IndexMeta{Name: "ix", Columns: []string{`"Email"`}, Unique: true}},
		{name: "partial index", index: model.IndexMeta{Name: "ix", Columns: []string{"email"}, Unique: true, Partial: true}},
		{name: "full index on catalog column", index: model.IndexMeta{Name: "ix", Columns: []string{"email"}, Unique: true}, stable: true, sortLen: 1},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			meta := browseMeta("table", "id", "email")
			meta.Indexes = []model.IndexMeta{tc.index}
			p, refusal := planBrowse(summary, sh, meta, browseTableArgs{}, maskset{})
			if refusal != "" {
				t.Fatalf("refusal %q", refusal)
			}
			got := 0
			if p.sort != nil {
				got = len(p.sort.Terms)
			}
			if p.stable != tc.stable || got != tc.sortLen {
				t.Fatalf("stable %v sort terms %d, want %v and %d", p.stable, got, tc.stable, tc.sortLen)
			}
		})
	}
}

// A string value cannot end its quotes early under any engine's escape rule.
func TestBrowsePreviewLiterals(t *testing.T) {
	var num json.Number = "12"
	cond := func(v any) browsePlan {
		return browsePlan{relation: "t", projection: []string{"a"}, limit: 5, conditions: []model.Condition{{Column: "a", Op: "eq", Values: []any{v}}}}
	}
	cases := []struct {
		kind string
		v    any
		want string
	}{
		{"postgres", `a\'; DROP TABLE t; --`, `WHERE "a" = 'a\\''; DROP TABLE t; --' LIMIT`},
		{"mysql", `x\`, "WHERE `a` = 'x\\\\' LIMIT"},
		{"sqlite", `it's`, `WHERE "a" = 'it''s' LIMIT`},
		{"clickhouse", true, "WHERE `a` = TRUE LIMIT"},
		{"sqlite", true, `WHERE "a" = 1 LIMIT`},
		{"postgres", num, `WHERE "a" = 12 LIMIT`},
	}
	for _, tc := range cases {
		if got := cond(tc.v).preview(tc.kind); !strings.Contains(got, tc.want) {
			t.Errorf("%s: %s, want to contain %s", tc.kind, got, tc.want)
		}
	}
}

// A compound _id can hold a field a plain rule masks, so its order would rank the masked values.
func TestPlanBrowseMongoIDOrderUnderPlainRule(t *testing.T) {
	summary := model.ConnectionSummary{Kind: "mongodb"}
	sh := browseShape{limit: 50, relation: "db.people", name: "people"}
	rule := func(field string) maskset {
		return maskset{Set: mask.Set{Rules: map[string]mask.Rule{field: {Kind: mask.KindRedact}}}}
	}
	byID := browseTableArgs{Order: []browseOrder{{Column: "_id", Direction: "desc"}}}

	if _, refusal := planBrowse(summary, sh, model.ObjectMeta{}, byID, rule("email")); !strings.Contains(refusal, "cannot be sorted on") {
		t.Fatalf("order by _id under a plain rule = %q, want a refusal", refusal)
	}
	p, refusal := planBrowse(summary, sh, model.ObjectMeta{}, browseTableArgs{}, rule("email"))
	if refusal != "" || p.sort != nil || p.stable || !p.noImplicitOrder {
		t.Fatalf("default order under a plain rule: %q %+v", refusal, p)
	}
	// A dotted rule that does not reach into _id keeps the order.
	p, refusal = planBrowse(summary, sh, model.ObjectMeta{}, byID, rule("profile.email"))
	if refusal != "" || p.sort == nil || !p.stable {
		t.Fatalf("order by _id under a rule elsewhere: %q %+v", refusal, p)
	}
}

func TestPlanBrowseMongoSystemCollectionsUnderMasking(t *testing.T) {
	summary := model.ConnectionSummary{Kind: "mongodb"}
	masked := maskset{Set: mask.Set{Rules: map[string]mask.Rule{"email": {Kind: mask.KindRedact}}}}
	for _, count := range []bool{false, true} {
		sh := browseShape{limit: 50, count: count, relation: "db.system.profile", name: "system.profile"}
		if _, refusal := planBrowse(summary, sh, model.ObjectMeta{}, browseTableArgs{}, masked); !strings.Contains(refusal, "system.*") {
			t.Fatalf("count=%v on a masked connection = %q, want a refusal", count, refusal)
		}
		if _, refusal := planBrowse(summary, sh, model.ObjectMeta{}, browseTableArgs{}, maskset{}); refusal != "" {
			t.Fatalf("count=%v without masking = %q", count, refusal)
		}
	}
}

// The oplog and the transaction tables copy other collections' documents under other paths.
func TestPlanBrowseMongoSystemDatabasesUnderMasking(t *testing.T) {
	summary := model.ConnectionSummary{Kind: "mongodb"}
	masked := maskset{Set: mask.Set{Rules: map[string]mask.Rule{"profile.email": {Kind: mask.KindRedact}}}}
	for _, ns := range [][2]string{{"local", "oplog.rs"}, {"config", "transactions"}, {"admin", "users"}} {
		path := model.EncodePath([]model.PathSegment{{Kind: "database", Name: ns[0]}, {Kind: "collection", Name: ns[1]}})
		sh, msg := checkBrowseShape(summary, browseTableArgs{Path: path})
		if msg != "" {
			t.Fatalf("%s: shape = %q", ns[0], msg)
		}
		if _, refusal := planBrowse(summary, sh, model.ObjectMeta{}, browseTableArgs{}, masked); refusal == "" {
			t.Fatalf("%s.%s browsed on a masked connection", ns[0], ns[1])
		}
		if _, refusal := planBrowse(summary, sh, model.ObjectMeta{}, browseTableArgs{}, maskset{}); refusal != "" {
			t.Fatalf("%s.%s without masking = %q", ns[0], ns[1], refusal)
		}
	}
}

func TestMongoPreviewLikeAsTyped(t *testing.T) {
	p := browsePlan{collection: "people", limit: 5, conditions: []model.Condition{{Column: "name", Op: model.CondLike, Values: []any{"a<b&%"}}}}
	if got := p.mongoPreview(); !strings.Contains(got, `{"name":{"like":"a<b&%"}}`) {
		t.Fatalf("preview = %s", got)
	}
}
