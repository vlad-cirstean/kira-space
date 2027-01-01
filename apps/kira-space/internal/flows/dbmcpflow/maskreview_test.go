package dbmcpflow

import (
	"database/sql"
	"encoding/json"
	"slices"
	"strings"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/prompts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/flowtest"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// column review. UI half: tests/ui/connection-mask-review.spec.ts, contract dbmcp-mask-review.

func (f *fixture) maskingPrompt(t *testing.T) bool {
	t.Helper()
	all, err := f.app.W.PromptsSvc.List()
	if err != nil {
		t.Fatal(err)
	}
	for _, p := range all {
		if p.Kind == prompts.KindMasking && p.Ref == f.connID {
			return true
		}
	}
	return false
}

func (f *fixture) execSQL(t *testing.T, stmts ...string) {
	t.Helper()
	// The background column review reads the file too; wait for its lock.
	db, err := sql.Open("sqlite", f.dbPath+"?_pragma=busy_timeout(5000)")
	if err != nil {
		t.Fatal(err)
	}
	defer db.Close()
	for _, s := range stmts {
		if _, err := db.Exec(s); err != nil {
			t.Fatal(err)
		}
	}
}

func (f *fixture) setReviewed(t *testing.T, cols ...string) {
	t.Helper()
	f.patchConn(t, f.connID, nodeSet{Path: []string{"mask_review"}, Value: map[string]any{"columns": cols}})
	f.waitMaskReview(t, f.connID)
}

// refreshColumns is the tree Refresh: a background check bypassing the metadata cache.
func (f *fixture) refreshColumns(t *testing.T) {
	t.Helper()
	if err := f.app.W.Tree.Invalidate(bridge.TreeInvalidateArgs{ConnectionID: f.connID}); err != nil {
		t.Fatalf("Invalidate: %v", err)
	}
	f.waitMaskReview(t, f.connID)
}

func (f *fixture) resultColumns(t *testing.T, r *mcp.CallToolResult) (cols, withheld []string) {
	t.Helper()
	var out struct {
		Columns         []struct{ Name string } `json:"columns"`
		WithheldColumns []string                `json:"withheldColumns"`
	}
	if err := json.Unmarshal([]byte(text(r)), &out); err != nil {
		t.Fatalf("result %q: %v", text(r), err)
	}
	for _, c := range out.Columns {
		cols = append(cols, c.Name)
	}
	return cols, out.WithheldColumns
}

// columnReview is withheldColumns in list: empty when review is off or nothing is pending.
func (f *fixture) columnReview(t *testing.T, sess *mcp.ClientSession) (withheld []string) {
	t.Helper()
	listed := listedConnections[struct {
		ID              string   `json:"id"`
		WithheldColumns []string `json:"withheldColumns"`
	}](t, sess)
	for _, c := range listed {
		if c.ID == f.connID {
			return c.WithheldColumns
		}
	}
	t.Fatalf("list %+v has no connection %s", listed, f.connID)
	return nil
}

func TestDbMcpColumnReview(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	const hush = "hush-value"

	// Off by default: every column reaches the agent.
	if w := f.columnReview(t, sess); len(w) != 0 {
		t.Fatalf("withheldColumns = %v without a mask_review key", w)
	}
	if cols, w := f.resultColumns(t, runQuery(t, sess, f.connID, "select * from notes")); len(cols) != 2 || len(w) != 0 {
		t.Fatalf("select * with review off = %v withheld %v, want both columns", cols, w)
	}
	if f.maskingPrompt(t) {
		t.Fatal("masking prompt open with review off")
	}

	f.setReviewed(t, "notes.id", "notes.body")
	if w := f.columnReview(t, sess); len(w) != 0 {
		t.Fatalf("withheldColumns = %v, want nothing withheld", w)
	}
	if cols, w := f.resultColumns(t, runQuery(t, sess, f.connID, "select * from notes")); len(cols) != 2 || len(w) != 0 {
		t.Fatalf("select * all reviewed = %v withheld %v", cols, w)
	}

	// A column appears out of band; Refresh withholds it and opens the prompt.
	f.execSQL(t, "alter table notes add column secret text", "update notes set secret = '"+hush+"'")
	f.refreshColumns(t)
	testx.WaitUntil(t, 5*time.Second, func() bool { return f.maskingPrompt(t) })
	if w := f.columnReview(t, sess); len(w) != 1 || w[0] != "notes.secret" {
		t.Fatalf("withheldColumns = %v, want [notes.secret]", w)
	}
	r := browseTableOf(t, sess, f.connID, "notes", nil)
	cols, w := f.resultColumns(t, r)
	if r.IsError || len(cols) != 2 || len(w) != 1 || w[0] != "secret" || strings.Contains(text(r), hush) {
		t.Fatalf("browse_table = %q, want secret dropped and named", text(r))
	}
	for _, args := range []map[string]any{
		{"columns": []any{"secret"}},
		{"filters": []any{map[string]any{"column": "secret", "op": "eq", "value": "x"}}},
		{"order": []any{map[string]any{"column": "secret", "direction": "asc"}}},
	} {
		r := browseTableOf(t, sess, f.connID, "notes", args)
		if !r.IsError || !strings.Contains(text(r), "withheld") && !strings.Contains(text(r), "secret") || strings.Contains(text(r), hush) {
			t.Fatalf("browse_table %v = %q (error %v), want a refusal and no value", args, text(r), r.IsError)
		}
	}
	if n := f.queueLen(t); n != 0 {
		t.Fatalf("a refused browse queued %d approvals", n)
	}
	// Column review does not reach a custom query.
	if r := runQuery(t, sess, f.connID, "select secret from notes"); r.IsError || !strings.Contains(text(r), hush) {
		t.Fatalf("run_query = %q, want the real value", text(r))
	}

	// A mask rule covers the column: not pending, prompt closed, value masked.
	f.maskColumn(t, "notes", "secret")
	f.waitMaskReview(t, f.connID)
	testx.WaitUntil(t, 5*time.Second, func() bool { return !f.maskingPrompt(t) })
	r = browseTableOf(t, sess, f.connID, "notes", nil)
	if cols, w := f.resultColumns(t, r); len(cols) != 3 || len(w) != 0 || strings.Contains(text(r), hush) {
		t.Fatalf("browse_table with a rule = %q, want secret returned masked", text(r))
	}

	// Without the rule it is pending again; confirming all reviews it.
	rules, err := f.app.W.MaskRules.List(bridge.MaskRulesListArgs{ConnectionID: f.connID})
	if err != nil || len(rules) != 1 {
		t.Fatalf("rules = %v (%v)", rules, err)
	}
	if err := f.app.W.MaskRules.Delete(bridge.MaskRulesDeleteArgs{ID: rules[0].ID}); err != nil {
		t.Fatal(err)
	}
	f.waitMaskReview(t, f.connID)
	testx.WaitUntil(t, 5*time.Second, func() bool { return f.maskingPrompt(t) })
	f.setReviewed(t, "notes.id", "notes.body", "notes.secret")
	testx.WaitUntil(t, 5*time.Second, func() bool { return !f.maskingPrompt(t) })
	if cols, w := f.resultColumns(t, runQuery(t, sess, f.connID, "select * from notes")); len(cols) != 3 || len(w) != 0 {
		t.Fatalf("select * after confirm = %v withheld %v", cols, w)
	}

	listing, err := f.app.W.MaskRules.ReviewColumns(bridge.MaskReviewColumnsArgs{ID: f.connID})
	if err != nil || !listing.Applicable || len(listing.Columns) != 3 {
		t.Fatalf("ReviewColumns = %+v (%v), want 3 columns", listing, err)
	}
	f.app.Contract(t, "dbmcp-mask-review", "MaskRulesService.ReviewColumns", listing, flowtest.Mask("checkedAt"))
	pending, err := f.app.W.MaskRules.ReviewPending(bridge.MaskReviewPendingArgs{ID: f.connID})
	if err != nil {
		t.Fatal(err)
	}
	f.app.Contract(t, "dbmcp-mask-review", "MaskRulesService.ReviewPending", pending)
}

// A column added outside MCP is withheld on the first result carrying it, no Refresh needed.
func TestDbMcpColumnReviewNewColumnWithinFreshness(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	const leak = "leak-value"
	f.setReviewed(t, "notes.id", "notes.body")
	// Primes the cached column check.
	if cols, w := f.resultColumns(t, browseTableOf(t, sess, f.connID, "notes", nil)); len(cols) != 2 || len(w) != 0 {
		t.Fatalf("browse_table all reviewed = %v withheld %v", cols, w)
	}

	f.execSQL(t, "alter table notes add column secret text", "update notes set secret = '"+leak+"'")
	r := browseTableOf(t, sess, f.connID, "notes", nil)
	if cols, w := f.resultColumns(t, r); r.IsError || len(cols) != 2 || len(w) != 1 || w[0] != "secret" || strings.Contains(text(r), leak) {
		t.Fatalf("browse_table after an out-of-band column = %q, want secret withheld", text(r))
	}

	// A new table whose column shares a reviewed column's name.
	f.execSQL(t, "create table other (id integer)", "alter table other add column body text", "insert into other (id, body) values (1, '"+leak+"')")
	// A browse finds only tables the cached tree lists.
	main := encodePath([]pathSegment{{Kind: "database", Name: "main"}})
	if d := callTool(t, sess, "describe", map[string]any{"connectionId": f.connID, "path": main, "refresh": true}); d.IsError {
		t.Fatalf("describe = %s", text(d))
	}
	r = browseTableOf(t, sess, f.connID, "other", nil)
	if !r.IsError || !strings.Contains(text(r), "withheld until the user reviews") || strings.Contains(text(r), leak) {
		t.Fatalf("browse_table other = %q, want every unreviewed column withheld", text(r))
	}
}

func TestDbMcpColumnReviewOutsideTableList(t *testing.T) {
	f := newFixture(t)
	f.setReviewed(t, "notes.id", "notes.body")
	f.patchConn(t, f.connID, nodeSet{Path: []string{"mcp", "tables"}, Value: []string{"notes"}})
	f.execSQL(t, "create table other (id integer primary key, token text)")
	f.refreshColumns(t)
	if f.maskingPrompt(t) {
		t.Fatal("a column of an unlisted table opened the masking prompt")
	}
	if n := f.waitMaskReview(t, f.connID); n != 0 {
		t.Fatalf("pending = %d, want 0 for an unlisted table", n)
	}
}

func TestDbMcpColumnReviewValidation(t *testing.T) {
	f := newFixture(t)
	// Each problem names the field: the app's check in words, the schema by its path.
	for i, v := range []any{map[string]any{"columns": []string{"a.b.c.d.e"}}, map[string]any{"columns": []string{""}}} {
		field := []string{"masking review list", "mask_review.columns.0"}[i]
		before := f.summary(t).MaskReviewOn
		err := f.tryPatch(t, f.connID, nodeSet{Path: []string{"mask_review"}, Value: v})
		if err == nil || !strings.Contains(err.Error(), field) {
			t.Fatalf("Patch mask_review %v = nil, want a validation error", v)
		}
		if after := f.summary(t).MaskReviewOn; after != before {
			t.Fatalf("mask review after a refused file edit = %v, want %v", after, before)
		}
	}
}

// a rule masks its column name in every table, so review counts it covered.
func TestDbMcpMaskRuleMatchesEveryTable(t *testing.T) {
	f := newFixture(t)
	sess := f.session(t)
	const local = "zed.person"
	f.setReviewed(t, "notes.id", "notes.body", "other.id")
	f.execSQL(t,
		"alter table notes add column secret text", "update notes set secret = '"+local+"@corp.test'",
		"create table other (id integer, secret text)", "insert into other (id, secret) values (1, '"+local+"@corp.test')")
	if _, err := f.app.W.MaskRules.Upsert(bridge.MaskRulesUpsertArgs{ConnectionID: f.connID, Fields: model.MaskRuleFields{TableName: "public.elsewhere", ColumnName: "secret", Kind: "email"}}); err != nil {
		t.Fatal(err)
	}
	f.waitMaskReview(t, f.connID)

	if n := f.waitMaskReview(t, f.connID); n != 0 {
		t.Fatalf("pending = %d, want 0: the rule covers secret in every table", n)
	}
	if f.maskingPrompt(t) {
		t.Fatal("masking prompt open although every column is covered")
	}
	for _, table := range []string{"notes", "other"} {
		r := browseTableOf(t, sess, f.connID, table, nil)
		cols, w := f.resultColumns(t, r)
		if r.IsError || len(w) != 0 || strings.Contains(text(r), local) || !slices.Contains(cols, "secret") {
			t.Fatalf("browse_table %s = %q withheld %v, want secret returned masked", table, text(r), w)
		}
	}
	// A custom query is not masked.
	if r := runQuery(t, sess, f.connID, "select secret from other"); r.IsError || !strings.Contains(text(r), local) {
		t.Fatalf("run_query = %q, want the real value", text(r))
	}

	listing, err := f.app.W.MaskRules.ReviewColumns(bridge.MaskReviewColumnsArgs{ID: f.connID})
	if err != nil || !listing.Applicable {
		t.Fatalf("ReviewColumns = %+v (%v)", listing, err)
	}
	var refs []string
	for _, c := range listing.Columns {
		refs = append(refs, c.Ref)
	}
	if !slices.Contains(refs, "notes.secret") || !slices.Contains(refs, "other.secret") {
		t.Fatalf("ReviewColumns refs = %v, want notes.secret and other.secret", refs)
	}
	f.app.Contract(t, "privacy-masking", "MaskRulesService.ReviewColumns", listing, flowtest.Mask("checkedAt"))
}

// waitMaskReview waits for the background column checks and returns what is pending.
func (f *fixture) waitMaskReview(t *testing.T, connID string) int {
	t.Helper()
	got, err := f.app.Test.WaitMaskReview(ctx, testseam.WaitMaskReviewArgs{ConnectionID: connID})
	if err != nil {
		t.Fatal(err)
	}
	return got.Pending
}
