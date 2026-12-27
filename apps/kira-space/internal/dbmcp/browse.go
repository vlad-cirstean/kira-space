package dbmcp

import (
	"bytes"
	"context"
	"encoding/json"
	"fmt"
	"strconv"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/queryplan"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/tableref"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// browse_table limits. The SDK enforces the schema maxima first; the handler re-checks them.
const (
	browseDefaultRows = 50
	browseMaxRows     = adapterhost.MaxBrowseRows
	browseMaxOffset   = 100000
	browseMaxColumns  = 200
	browseMaxFilters  = 20
	browseMaxInValues = 50
	browseMaxOrder    = 5
	browseMaxString   = 1000
)

// browseScalar is one filter value: a string, boolean or number kept as exact JSON text.
type browseScalar struct{ v any }

func (b *browseScalar) UnmarshalJSON(data []byte) error {
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.UseNumber()
	var v any
	if err := dec.Decode(&v); err != nil {
		return err
	}
	switch v.(type) {
	case string, bool, json.Number:
		b.v = v
		return nil
	}
	return fmt.Errorf("a filter value is a string, number or boolean")
}

func (b browseScalar) MarshalJSON() ([]byte, error) { return json.Marshal(b.v) }

type browseFilter struct {
	Column string         `json:"column"`
	Op     string         `json:"op"`
	Value  *browseScalar  `json:"value,omitempty"`
	Values []browseScalar `json:"values,omitempty"`
}

type browseOrder struct {
	Column    string `json:"column"`
	Direction string `json:"direction"`
}

type browseTableArgs struct {
	ConnectionID string         `json:"connectionId"`
	Path         string         `json:"path"`
	Columns      []string       `json:"columns,omitempty"`
	Filters      []browseFilter `json:"filters,omitempty"`
	Order        []browseOrder  `json:"order,omitempty"`
	Limit        int            `json:"limit,omitempty"`
	Offset       int            `json:"offset,omitempty"`
	// Count returns the matching row count instead of rows; it takes filters only.
	Count bool `json:"count,omitempty"`
	// Exemption asks the user to lift an earlier refusal's limits for this exact call.
	Exemption *exemptionArgs `json:"exemption,omitempty"`
	// Confirm asks the user to approve even when the connection's policy allows.
	Confirm string `json:"confirm,omitempty"`
}

// browseOps maps each filter op to its value count: 0 none, 1 one, -1 several.
var browseOps = map[string]int{
	model.CondEq: 1, model.CondNe: 1, model.CondLt: 1, model.CondLte: 1, model.CondGt: 1, model.CondGte: 1,
	model.CondLike: 1, model.CondIn: -1, model.CondIsNull: 0, model.CondNotNull: 0,
}

// browseShape is the spec checked without the table's columns.
type browseShape struct {
	limit, offset int
	count         bool
	relation      string
	// name is the bare table or collection name.
	name     string
	database string
}

// checkBrowseShape validates the spec; a non-empty msg refuses, never quoting a filter value.
func checkBrowseShape(summary model.ConnectionSummary, args browseTableArgs) (browseShape, string) {
	sh := browseShape{limit: args.Limit, offset: args.Offset, count: args.Count}
	if args.Count && (len(args.Columns) > 0 || len(args.Order) > 0 || args.Limit != 0 || args.Offset != 0) {
		return sh, "count takes filters only; drop columns, order, limit and offset"
	}
	if sh.limit == 0 {
		sh.limit = browseDefaultRows
	}
	switch {
	case sh.limit < 0 || sh.limit > browseMaxRows:
		return sh, fmt.Sprintf("limit is 1 to %d", browseMaxRows)
	case sh.offset < 0 || sh.offset > browseMaxOffset:
		return sh, fmt.Sprintf("offset is 0 to %d", browseMaxOffset)
	case len(args.Columns) > browseMaxColumns:
		return sh, fmt.Sprintf("columns takes at most %d names", browseMaxColumns)
	case len(args.Filters) > browseMaxFilters:
		return sh, fmt.Sprintf("filters takes at most %d entries", browseMaxFilters)
	case len(args.Order) > browseMaxOrder:
		return sh, fmt.Sprintf("order takes at most %d entries", browseMaxOrder)
	}
	for i, f := range args.Filters {
		if msg := checkFilterShape(i, f); msg != "" {
			return sh, msg
		}
	}
	for i, o := range args.Order {
		if o.Direction != "asc" && o.Direction != "desc" {
			return sh, fmt.Sprintf("order[%d].direction is asc or desc", i)
		}
	}
	p, err := model.DecodePath(summary.ID, args.Path)
	ref, ok := tableref.FromPath(summary.Kind, p.Segments)
	if err != nil || !ok || len(p.Segments) != browseDepth(summary.Kind) {
		return sh, "browse_table needs a table path from describe"
	}
	sh.relation, sh.database, sh.name = relationOf(summary.Kind, ref), ref.Database, ref.Name
	return sh, ""
}

func checkFilterShape(i int, f browseFilter) string {
	want, ok := browseOps[f.Op]
	if !ok {
		return fmt.Sprintf("filters[%d].op %q is not one of eq, ne, lt, lte, gt, gte, in, like, isNull, notNull", i, f.Op)
	}
	switch {
	case want == 0 && (f.Value != nil || len(f.Values) > 0):
		return fmt.Sprintf("filters[%d]: %s takes no value", i, f.Op)
	case want == 1 && (f.Value == nil || len(f.Values) > 0):
		return fmt.Sprintf("filters[%d]: %s takes one value", i, f.Op)
	case want == -1 && (f.Value != nil || len(f.Values) == 0 || len(f.Values) > browseMaxInValues):
		return fmt.Sprintf("filters[%d]: in takes values with 1 to %d entries", i, browseMaxInValues)
	}
	vals := f.Values
	if f.Value != nil {
		vals = []browseScalar{*f.Value}
	}
	for _, v := range vals {
		if s, isStr := v.v.(string); isStr && (len([]rune(s)) > browseMaxString || strings.ContainsRune(s, 0)) {
			return fmt.Sprintf("filters[%d]: a string value is at most %d characters and holds no NUL", i, browseMaxString)
		}
	}
	return ""
}

// browseDepth is the path depth of one relation: database, schema, table on postgres; database,
// table elsewhere.
func browseDepth(kind string) int { return containerDepth(kind) + 1 }

func relationOf(kind string, r tableref.Ref) string {
	switch kind {
	case "postgres":
		return quoteIdent(kind, r.Schema) + "." + quoteIdent(kind, r.Name)
	case "sqlite":
		return quoteIdent(kind, r.Name)
	case "mongodb":
		return r.Database + "." + r.Name
	}
	return quoteIdent(kind, r.Database) + "." + quoteIdent(kind, r.Name)
}

func quoteIdent(kind, name string) string {
	q := "`"
	if kind == "postgres" || kind == "sqlite" {
		q = `"`
	}
	return q + strings.ReplaceAll(name, q, q+q) + q
}

// browsePlan is a validated spec resolved against the table's columns and the mask state.
type browsePlan struct {
	relation string
	// collection is the name the MongoDB preview spells.
	collection string
	projection []string
	withheld   []string
	// nested are the columns left out because masking cannot see inside them.
	nested     []string
	conditions []model.Condition
	sort       *model.SortSpec
	limit      int
	offset     int
	count      bool
	// stable means the order ends in the table's key, so pages cannot overlap.
	stable     bool
	pagingNote string
	// noImplicitOrder stops the adapter adding an order of its own, which could sort by a masked
	// column.
	noImplicitOrder bool
}

const maxListedColumns = 100

func unknownColumnMessage(relation, column string, meta model.ObjectMeta) string {
	names := make([]string, 0, len(meta.Columns))
	for _, c := range meta.Columns {
		names = append(names, c.Name)
	}
	more := ""
	if len(names) > maxListedColumns {
		more = fmt.Sprintf(" (+%d more)", len(names)-maxListedColumns)
		names = names[:maxListedColumns]
	}
	return fmt.Sprintf("column %q is not on %s. Columns: %s%s", column, relation, strings.Join(names, ", "), more)
}

// browseRules resolves a shape-checked spec against one kind's names: SQL against the catalog's
// columns, MongoDB against field paths.
type browseRules interface {
	project(p *browsePlan, requested []string) string
	filter(p *browsePlan, filters []browseFilter) string
	order(p *browsePlan, order []browseOrder) string
	stabilize(p *browsePlan)
}

// planBrowse applies masking to a shape-checked spec.
func planBrowse(summary model.ConnectionSummary, sh browseShape, meta model.ObjectMeta, args browseTableArgs, mk maskset) (browsePlan, string) {
	p := browsePlan{relation: sh.relation, collection: sh.name, limit: sh.limit, offset: sh.offset, count: sh.count}
	mongo := summary.Kind == "mongodb"
	if (meta.Kind == "view" || meta.Kind == "matview") && !mk.Empty() {
		what := "base tables only on a connection with masking: a view can rename a masked column"
		if mongo {
			what = "collections only on a connection with masking: a view can rename a masked field"
		}
		return p, "browse_table reads " + what + ". Use run_query where read is allowed."
	}
	// system.profile and its like hold other queries' values under paths no mask rule names.
	// So do mongod's own databases, the oplog and transaction tables first.
	if mongo && !mk.Empty() && (strings.HasPrefix(sh.name, "system.") || adapters.MongoSystemDatabase(sh.database)) {
		return p, "browse_table does not read system.* collections or the admin, local and config databases on a connection with masking: they can hold masked values. Use run_query where read is allowed."
	}
	var r browseRules = newSQLRules(sh.relation, meta, mk)
	if mongo {
		r = docRules{relation: sh.relation, mk: mk}
	}
	if sh.count {
		// A count returns no column: nothing to project, order or page.
		return p, r.filter(&p, args.Filters)
	}
	if msg := r.project(&p, args.Columns); msg != "" {
		return p, msg
	}
	if msg := r.filter(&p, args.Filters); msg != "" {
		return p, msg
	}
	if msg := r.order(&p, args.Order); msg != "" {
		return p, msg
	}
	r.stabilize(&p)
	return p, ""
}

func conditionOf(f browseFilter) model.Condition {
	c := model.Condition{Column: f.Column, Op: f.Op}
	if f.Value != nil {
		c.Values = []any{f.Value.v}
	}
	for _, v := range f.Values {
		c.Values = append(c.Values, v.v)
	}
	return c
}

func isNullTest(op string) bool { return op == model.CondIsNull || op == model.CondNotNull }

type sqlRules struct {
	relation string
	meta     model.ObjectMeta
	mk       maskset
	known    map[string]bool
	// nested holds the nested columns on a connection with masking; empty otherwise.
	nested map[string]bool
}

// newSQLRules matches names against the catalog exactly; masked and withheld names fold to lower
// case.
func newSQLRules(relation string, meta model.ObjectMeta, mk maskset) sqlRules {
	r := sqlRules{relation: relation, meta: meta, mk: mk, known: make(map[string]bool, len(meta.Columns)), nested: map[string]bool{}}
	for _, c := range meta.Columns {
		r.known[c.Name] = true
		if c.Nested && !mk.Empty() {
			r.nested[c.Name] = true
		}
	}
	return r
}

func (r sqlRules) masked(name string) bool { _, ok := r.mk.RuleFor(name); return ok }

func (r sqlRules) withheld(name string) bool { return r.mk.withheld[strings.ToLower(name)] }

func nestedRefusal(column, relation, use string) string {
	return fmt.Sprintf("column %s on %s holds nested values that masking cannot see inside, so browse_table cannot %s it on a connection with masking.", column, relation, use)
}

func (r sqlRules) project(p *browsePlan, requested []string) string {
	all := len(requested) == 0
	if all {
		for _, c := range r.meta.Columns {
			requested = append(requested, c.Name)
		}
	}
	seen := map[string]bool{}
	for _, name := range requested {
		if !r.known[name] {
			return unknownColumnMessage(r.relation, name, r.meta)
		}
		if seen[name] {
			return fmt.Sprintf("columns lists %q twice", name)
		}
		seen[name] = true
		if r.withheld(name) {
			p.withheld = append(p.withheld, name)
			continue
		}
		if r.nested[name] {
			if !all {
				return nestedRefusal(name, r.relation, "return")
			}
			p.nested = append(p.nested, name)
			continue
		}
		p.projection = append(p.projection, name)
	}
	if len(p.projection) == 0 {
		if len(p.nested) > 0 {
			return fmt.Sprintf("no column of %s can be returned on a connection with masking: each is nested or withheld until the user reviews masking", r.relation)
		}
		return fmt.Sprintf("every requested column on %s is withheld until the user reviews masking", r.relation)
	}
	return ""
}

// filter turns filters into conditions; a masked column takes only null tests, since equality,
// range and like let a guess be confirmed.
func (r sqlRules) filter(p *browsePlan, filters []browseFilter) string {
	for _, f := range filters {
		if !r.known[f.Column] {
			return unknownColumnMessage(r.relation, f.Column, r.meta)
		}
		if r.withheld(f.Column) {
			return newColumnUnreviewedRefusedError(f.Column)
		}
		nullTest := isNullTest(f.Op)
		if r.nested[f.Column] && !nullTest {
			return nestedRefusal(f.Column, r.relation, "compare")
		}
		if r.masked(f.Column) && !nullTest {
			return fmt.Sprintf("column %s on %s is masked; browse_table filters it only with isNull or notNull. A comparison would let rows chosen by value reveal it.", f.Column, r.relation)
		}
		p.conditions = append(p.conditions, conditionOf(f))
	}
	return ""
}

// order fills p.sort; order plus offset is a binary search, so a masked column cannot be sorted.
func (r sqlRules) order(p *browsePlan, order []browseOrder) string {
	if len(order) == 0 {
		return ""
	}
	terms := make([]model.SortTerm, 0, len(order))
	for _, o := range order {
		if !r.known[o.Column] {
			return unknownColumnMessage(r.relation, o.Column, r.meta)
		}
		if r.withheld(o.Column) {
			return newColumnUnreviewedRefusedError(o.Column)
		}
		if r.masked(o.Column) {
			return fmt.Sprintf("column %s on %s is masked and cannot be sorted on; the order would reveal its values' order.", o.Column, r.relation)
		}
		if r.nested[o.Column] {
			return nestedRefusal(o.Column, r.relation, "sort by")
		}
		terms = append(terms, model.SortTerm{Column: o.Column, Direction: o.Direction})
	}
	p.sort = &model.SortSpec{Kind: "structured", Terms: terms}
	return ""
}

const (
	noKeyPagingNote     = "no primary or unique NOT NULL key: rows with equal order values can repeat or be skipped across pages; filter on a unique column to page instead"
	maskedKeyPagingNote = "the key column is masked, so it is not added to the order: rows can repeat or be skipped across pages"
)

// keyColumns is the primary key, else the first full unique index over NOT NULL catalog columns.
func (r sqlRules) keyColumns() []string {
	if len(r.meta.PrimaryKey) > 0 {
		return r.meta.PrimaryKey
	}
	nullable := make(map[string]bool, len(r.meta.Columns))
	for _, c := range r.meta.Columns {
		nullable[c.Name] = c.Nullable
	}
	for _, ix := range r.meta.Indexes {
		// Partial indexes are unique only inside their predicate; non-catalog index columns
		// (expressions, quoted names) cannot be sort terms.
		if !ix.Unique || ix.Partial || len(ix.Columns) == 0 {
			continue
		}
		notNull := true
		for _, c := range ix.Columns {
			if nullable[c] || !r.known[c] {
				notNull = false
				break
			}
		}
		if notNull {
			return ix.Columns
		}
	}
	return nil
}

// stabilize appends the table key to the order so offset pages cannot overlap; a missing, masked or
// withheld key appends nothing and sets pagingNote.
func (r sqlRules) stabilize(p *browsePlan) {
	p.noImplicitOrder = !r.mk.Empty()
	key := r.keyColumns()
	if len(key) == 0 {
		p.pagingNote = noKeyPagingNote
		return
	}
	for _, c := range key {
		if r.masked(c) || r.withheld(c) || r.nested[c] {
			p.pagingNote = maskedKeyPagingNote
			return
		}
	}
	dir := "asc"
	var terms []model.SortTerm
	if p.sort != nil {
		terms = p.sort.Terms
		dir = terms[len(terms)-1].Direction
	}
	have := make(map[string]bool, len(terms))
	for _, t := range terms {
		have[t.Column] = true
	}
	for _, c := range key {
		if !have[c] {
			terms = append(terms, model.SortTerm{Column: c, Direction: dir})
		}
	}
	p.sort = &model.SortSpec{Kind: "structured", Terms: terms}
	p.stable = true
}

// preview is the display-only SELECT the approval and EXPLAIN see; literals are spelled so no
// string can end its quotes early.
func (p browsePlan) preview(kind string) string {
	if kind == "mongodb" {
		return p.mongoPreview()
	}
	var b strings.Builder
	if p.count {
		b.WriteString("SELECT count(*) FROM " + p.relation)
	} else {
		cols := make([]string, len(p.projection))
		for i, c := range p.projection {
			cols[i] = quoteIdent(kind, c)
		}
		b.WriteString("SELECT " + strings.Join(cols, ", ") + " FROM " + p.relation)
	}
	for i, c := range p.conditions {
		if i == 0 {
			b.WriteString(" WHERE ")
		} else {
			b.WriteString(" AND ")
		}
		b.WriteString(conditionPreview(kind, c))
	}
	if p.count {
		return b.String()
	}
	if p.sort != nil {
		terms := make([]string, len(p.sort.Terms))
		for i, t := range p.sort.Terms {
			terms[i] = quoteIdent(kind, t.Column) + " " + strings.ToUpper(t.Direction)
		}
		b.WriteString(" ORDER BY " + strings.Join(terms, ", "))
	}
	b.WriteString(" LIMIT " + strconv.Itoa(p.limit) + " OFFSET " + strconv.Itoa(p.offset))
	return b.String()
}

func conditionPreview(kind string, c model.Condition) string {
	col := quoteIdent(kind, c.Column)
	switch c.Op {
	case model.CondIsNull:
		return col + " IS NULL"
	case model.CondNotNull:
		return col + " IS NOT NULL"
	case model.CondIn:
		lits := make([]string, len(c.Values))
		for i, v := range c.Values {
			lits[i] = literalPreview(kind, v)
		}
		return col + " IN (" + strings.Join(lits, ", ") + ")"
	}
	return col + " " + adapters.ConditionOperators[c.Op] + " " + literalPreview(kind, c.Values[0])
}

func literalPreview(kind string, v any) string {
	switch x := v.(type) {
	case bool:
		switch {
		case kind == "sqlite" && x:
			return "1"
		case kind == "sqlite":
			return "0"
		case x:
			return "TRUE"
		}
		return "FALSE"
	case json.Number:
		return x.String()
	case string:
		// Backslashes are doubled where they can escape, so the closing quote stays a quote in
		// every backslash-escaping engine mode.
		if kind != "sqlite" {
			x = strings.ReplaceAll(x, `\`, `\\`)
		}
		return "'" + strings.ReplaceAll(x, "'", "''") + "'"
	}
	return "NULL"
}

// browseCall is the call the seams see: the preview stands in for the statement, binding an
// exemption to this exact spec.
func browseCall(args browseTableArgs, preview string) runQueryArgs {
	return runQueryArgs{ConnectionID: args.ConnectionID, SQL: preview, Path: args.Path, Mode: modeMasked, Exemption: args.Exemption, Confirm: args.Confirm}
}

// browseTable is the browse_table handler; gate order: resolve, kind, masked verdict, spec shape,
// allow list, connect, describe, mask state, column rules, exemption, EXPLAIN, limits, approval,
// re-check, execute, render, review.
func (s *Server) browseTable(ctx context.Context, _ *mcp.CallToolRequest, args browseTableArgs) (*mcp.CallToolResult, any, error) {
	confirm, msg := confirmText(args.Confirm, queryNothingRan)
	if msg != "" {
		return errResult(msg)
	}
	args.Confirm = confirm
	rv, sh, res, out, err, done := s.resolveBrowse(args)
	if done {
		return res, out, err
	}
	set, serr := allowListOf(rv.summary)
	if serr != nil {
		return badListResult(rv.summary)
	}
	if msg := allowedPath(rv.summary, set, args.Path, true); msg != "" {
		return errResult(msg)
	}
	state, cerr := s.connectForQuery(ctx, args.ConnectionID)
	if cerr != nil {
		return toolError(cerr)
	}
	if state.Status != "connected" {
		return errResult(connectStateError(state))
	}
	mk, refusal, merr := s.maskStateFor(ctx, rv.summary)
	if refusal != nil || merr != nil {
		return refusal, nil, merr
	}
	meta, derr := s.describeRelation(ctx, rv.summary, args.Path, !mk.Empty() || rv.summary.MaskReviewOn)
	if derr != nil {
		return toolError(derr)
	}
	mk, refusal, merr = s.coverColumns(ctx, rv.summary, meta, args.Path, mk)
	if refusal != nil || merr != nil {
		return refusal, nil, merr
	}
	plan, msg := planBrowse(rv.summary, sh, meta, args, mk)
	if msg != "" {
		return errResult(msg)
	}
	preview := plan.preview(rv.summary.Kind)
	call := browseCall(args, preview)
	rv.maxRows = plan.limit
	if plan.count {
		rv.maxRows = 1
	}

	ex, res, out, err, done := s.claimExemption(call, rv)
	if done {
		return res, out, err
	}
	s.planBrowseCall(ctx, &rv, preview, args.Path, ex)
	if res, out, err, done := s.checkLimits(ctx, call, rv, ex); done {
		return res, out, err
	}
	waited := ex != nil || rv.verdict == "prompt" || args.Confirm != ""
	if ex != nil {
		if res, out, err, done := s.awaitExemption(ctx, call, &rv, ex, rv.plan); done {
			return res, out, err
		}
	} else if res, out, err, done := s.awaitApproval(ctx, call, &rv, rv.plan); done {
		return res, out, err
	}
	// The summary was re-resolved after the wait: the allow list may have changed.
	if set, serr = allowListOf(rv.summary); serr != nil {
		return badListResult(rv.summary)
	}
	if msg := allowedPath(rv.summary, set, args.Path, true); msg != "" {
		return errResult(msg)
	}

	res, out, err, rendered, executed := s.executeBrowse(ctx, call, args, rv, sh, preview, ex, waited)
	if !executed {
		return res, out, err
	}
	if !rv.reviewRequested && !s.reviewForMode(rv.summary, modeMasked) {
		return res, out, err
	}
	return s.reviewResponse(ctx, call, rv, rendered, res, out, err)
}

// resolveBrowse is the gate part needing no connection: resolve, kind, masked verdict, spec shape;
// done means browseTable returns.
func (s *Server) resolveBrowse(args browseTableArgs) (rv queryResolution, sh browseShape, res *mcp.CallToolResult, out any, err error, done bool) {
	rv.summary, err = s.resolveEnabled(args.ConnectionID)
	if err != nil {
		res, out, err = errResult(err.Error())
		return rv, sh, res, out, err, true
	}
	if !HasBrowse(rv.summary.Kind) {
		res, out, err = errResult(fmt.Sprintf("connection %q (%s) has no structured browse; use run_query (mode read) where read is allowed", rv.summary.Name, rv.summary.Kind))
		return rv, sh, res, out, err, true
	}
	rv.mode, rv.class = modeMasked, adapters.ClassRead
	rv.verdict = modeVerdict(rv.summary, modeMasked)
	if rv.verdict == "deny" {
		msg := fmt.Sprintf("connection %q does not allow masked reads over MCP. Allowed: %s", rv.summary.Name, accessOf(rv.summary).Summary)
		if modesOf(rv.summary).read != "deny" {
			msg += ". Use run_query (mode read)"
		}
		res, out, err = errResult(msg)
		return rv, sh, res, out, err, true
	}
	var msg string
	if sh, msg = checkBrowseShape(rv.summary, args); msg != "" {
		res, out, err = errResult(msg)
		return rv, sh, res, out, err, true
	}
	rv.threshold = s.thresholdFor(rv.summary)
	return rv, sh, nil, nil, nil, false
}

// describeRelation is the table's columns with its real kind. A browse under masking or column
// review passes refresh: a cached entry may lack new columns and the nested flags, or call a table
// what is now a view.
func (s *Server) describeRelation(ctx context.Context, summary model.ConnectionSummary, path string, refresh bool) (model.ObjectMeta, error) {
	p, err := model.DecodePath(summary.ID, path)
	if err != nil || len(p.Segments) == 0 {
		return model.ObjectMeta{}, adapters.Contract("browse_table needs a table path from describe", err)
	}
	name := p.Segments[len(p.Segments)-1].Name
	notListed := adapters.New(adapters.CodeNotFound, "table "+name+" is not listed under its schema", nil)
	// A MongoDB browse needs no columns, and Describe fails on a view; only the tree node marks
	// one.
	if summary.Kind != "mongodb" {
		desc, err := s.cfg.Tree.Describe(ctx, summary.ID, path, refresh, nil)
		if err != nil {
			return model.ObjectMeta{}, err
		}
		if !tableref.IsRelationKind(desc.Meta.Kind) {
			return desc.Meta, notListed
		}
		return desc.Meta, nil
	}
	children, err := s.cfg.Tree.Children(ctx, summary.ID, model.EncodePath(p.Segments[:len(p.Segments)-1]), refresh)
	if err != nil {
		return model.ObjectMeta{}, err
	}
	var meta model.ObjectMeta
	for _, n := range children.Nodes {
		if n.Name == name && tableref.IsRelationKind(n.Kind) {
			meta.Kind = n.Kind
			if n.Detail != nil && *n.Detail == "view" {
				meta.Kind = "view"
			}
			return meta, nil
		}
	}
	return meta, notListed
}

// planBrowseCall runs the call's one EXPLAIN when plans are checked and the engine estimates rows
// (not sqlite).
func (s *Server) planBrowseCall(ctx context.Context, rv *queryResolution, preview, path string, ex *claimedExemption) {
	if !rv.summary.McpAutoExplain || !queryplan.HasRowEstimate(rv.summary.Kind) {
		return
	}
	plan, err := s.planStatements(ctx, rv.summary, queryplan.StatementsFor(rv.summary.Kind, preview), path, nil, rv.threshold)
	if err != nil && ex.covers(LimitExpensiveQuery) {
		s.log.Warn("dbmcp: browse_table: EXPLAIN failed on an exempted call, approving without a plan", "connectionId", rv.summary.ID, "err", err)
		return
	}
	rv.plan, rv.planErr = plan, err
}

// executeBrowse re-plans on fresh mask state (a column masked during approval is caught), reads and
// renders one page. Without an approval wait the catalog entry just read for planning stands.
func (s *Server) executeBrowse(ctx context.Context, call runQueryArgs, args browseTableArgs, rv queryResolution, sh browseShape, preview string, ex *claimedExemption, waited bool) (res *mcp.CallToolResult, out any, err error, rendered maskset, executed bool) {
	set, refusal, merr := s.maskStateFor(ctx, rv.summary)
	if refusal != nil || merr != nil {
		return refusal, nil, merr, set, false
	}
	meta, derr := s.describeRelation(ctx, rv.summary, args.Path, waited && (!set.Empty() || rv.summary.MaskReviewOn))
	if derr != nil {
		res, out, err = toolError(derr)
		return res, out, err, set, false
	}
	set, refusal, merr = s.coverColumns(ctx, rv.summary, meta, args.Path, set)
	if refusal != nil || merr != nil {
		return refusal, nil, merr, set, false
	}
	plan, msg := planBrowse(rv.summary, sh, meta, args, set)
	if msg != "" || plan.preview(rv.summary.Kind) != preview {
		res, out, err = errResult(fmt.Sprintf("masking or the table's columns on %q changed while this call waited; run it again", rv.summary.Name))
		return res, out, err, set, false
	}
	var mk *maskset
	if !set.Empty() {
		mk = &set
	}

	req := adapterhost.ExecuteRequestWire{}
	for _, l := range s.limits {
		el, ok := l.(ExecLimit)
		if !ok {
			continue
		}
		var done func()
		ctx, done = el.Apply(ctx, s.limitCall(call, rv, ex.covers(l.Name())), &req)
		defer done()
	}
	started := time.Now()
	if plan.count {
		cr, rerr := s.cfg.Query.BrowseCount(ctx, adapterhost.BrowseCountRequest{
			OpID: ids.NewID(), ConnectionID: args.ConnectionID, Path: args.Path, Conditions: plan.conditions,
			StatementTimeout: req.StatementTimeout, TimeoutByEngine: req.TimeoutByEngine,
		})
		if rerr != nil {
			res, out, err, executed = s.browseFailure(call, rv, ex, rerr, started, mk != nil)
			return res, out, err, set, executed
		}
		// No cell reaches the agent; set is still what a held result is checked against.
		res, out, err = jsonResult(browseCountResult{Count: cr.Value, Exact: cr.Exact, Plan: summaryOf(rv.plan, rv.threshold)})
		return res, out, err, set, true
	}
	pg, rerr := s.cfg.Query.Browse(ctx, adapterhost.BrowseRequest{
		OpID: ids.NewID(), ConnectionID: args.ConnectionID, Path: args.Path,
		Projection: plan.projection, Conditions: plan.conditions, Sort: plan.sort,
		PageSize: plan.limit, Offset: plan.offset, NoImplicitOrder: plan.noImplicitOrder,
		StatementTimeout: req.StatementTimeout, TimeoutByEngine: req.TimeoutByEngine,
	})
	if rerr != nil {
		res, out, err, executed = s.browseFailure(call, rv, ex, rerr, started, mk != nil)
		return res, out, err, set, executed
	}
	switch pg := pg.(type) {
	case page.TabularPage:
		res, out, err = jsonResult(renderBrowsePage(pg, plan, mk, summaryOf(rv.plan, rv.threshold)))
	case page.DocumentPage:
		res, out, err = jsonResult(renderBrowseDocuments(pg, plan, mk, summaryOf(rv.plan, rv.threshold)))
	default:
		return nil, nil, fmt.Errorf("dbmcp: browse_table: engine returned a %T page", pg), set, true
	}
	return res, out, err, set, true
}

// browseFailure maps an engine error to the tool result: a limit hit refuses, else a tool error,
// masked-safe under masking.
func (s *Server) browseFailure(call runQueryArgs, rv queryResolution, ex *claimedExemption, rerr error, started time.Time, masked bool) (res *mcp.CallToolResult, out any, err error, executed bool) {
	if hits := s.execHits(call, rv, ex, rerr, time.Since(started)); len(hits) > 0 {
		res, out, err = s.refuseByLimits(rv.summary, ex, hits, call)
		return res, out, err, false
	}
	if masked {
		res, out, err = maskedToolError(rerr)
		return res, out, err, true
	}
	res, out, err = toolError(rerr)
	return res, out, err, true
}
