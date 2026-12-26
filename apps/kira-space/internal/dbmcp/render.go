package dbmcp

import (
	"encoding/json"
	"errors"
	"fmt"
	"maps"
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mask"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/maskreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// maskset is a render's masking: rules plus columns withheld until reviewed.
type maskset struct {
	mask.Set
	// withheld holds lowercased result column names to drop.
	withheld map[string]bool
	// review is the column check withheld came from.
	review maskreview.Withheld
}

// Empty reports whether nothing is masked and nothing is withheld.
func (m maskset) Empty() bool { return m.Set.Empty() && len(m.withheld) == 0 }

// Equal reports whether o applies the same rules, key and withheld names.
func (m maskset) Equal(o maskset) bool {
	return m.Set.Equal(o.Set) && maps.Equal(m.withheld, o.withheld)
}

// textResult wraps text as success; any Out keeps the SDK from publishing a schema.
func textResult(text string) (*mcp.CallToolResult, any, error) {
	return &mcp.CallToolResult{Content: []mcp.Content{&mcp.TextContent{Text: text}}}, nil, nil
}

// errResult wraps text as a caller-correctable IsError; bare Go errors are internal faults.
func errResult(text string) (*mcp.CallToolResult, any, error) {
	return &mcp.CallToolResult{
		Content: []mcp.Content{&mcp.TextContent{Text: text}},
		IsError: true,
	}, nil, nil
}

// jsonResult marshals compact JSON; the client composes SQL, and JSON round-trips odd identifiers
// exactly.
func jsonResult(v any) (*mcp.CallToolResult, any, error) {
	encoded, err := json.Marshal(v)
	if err != nil {
		return nil, nil, fmt.Errorf("dbmcp: encode result: %w", err)
	}
	return textResult(string(encoded))
}

// toolError maps a caller-correctable *adapters.Error or *ipcerr.Error to a code-prefixed IsError
// result.
func toolError(err error) (*mcp.CallToolResult, any, error) {
	if code, ok := adapters.CodeOf(err); ok {
		return errResult(fmt.Sprintf("%s: %s", code, err.Error()))
	}
	var ipcErr *ipcerr.Error
	if errors.As(err, &ipcErr) {
		return errResult(fmt.Sprintf("%s: %s", ipcErr.Code, ipcErr.Message))
	}
	return nil, nil, err
}

// errorCode extracts an adapter or ipcerr code; false for internal faults.
func errorCode(err error) (string, bool) {
	if code, ok := adapters.CodeOf(err); ok {
		return string(code), true
	}
	var ipcErr *ipcerr.Error
	if errors.As(err, &ipcErr) {
		return ipcErr.Code, true
	}
	return "", false
}

// maskedToolError keeps the code but fixes the message: driver errors embed failed values.
func maskedToolError(err error) (*mcp.CallToolResult, any, error) {
	if code, ok := errorCode(err); ok {
		return errResult(fmt.Sprintf("%s: query failed (message withheld — this connection has active PII masking rules)", code))
	}
	return nil, nil, err
}

// columnReviewView is list' column review summary, from cached state only.
type columnReviewView struct {
	On bool `json:"on"`
	// Withheld lists columns results drop, capped at maskedColumnsMaxListed; More counts the rest.
	Withheld   []string `json:"withheld,omitempty"`
	More       int      `json:"more,omitempty"`
	Incomplete bool     `json:"incomplete,omitempty"`
}

func (s *Server) columnReviewViewOf(c model.ConnectionSummary) *columnReviewView {
	if !maskreview.Applies(c.Kind) {
		return nil
	}
	v := &columnReviewView{On: c.MaskReviewOn}
	if !v.On {
		return v
	}
	w, ok := s.cfg.ColumnReview.Cached(c.ID)
	if !ok {
		return v
	}
	v.Incomplete = w.Incomplete != ""
	v.Withheld = w.Pending
	if len(v.Withheld) > maskedColumnsMaxListed {
		v.More = len(v.Withheld) - maskedColumnsMaxListed
		v.Withheld = v.Withheld[:maskedColumnsMaxListed]
	}
	return v
}

// maskedColumnsMaxListed caps the list at 50, then a trailing "+N more" summary.
const maskedColumnsMaxListed = 50

// maskedColumnsFor formats rules as sorted "table.column: kind", capped.
func maskedColumnsFor(rules []model.MaskRule) []string {
	if len(rules) == 0 {
		return nil
	}
	entries := make([]string, len(rules))
	for i, r := range rules {
		entries[i] = fmt.Sprintf("%s.%s: %s", r.TableName, r.ColumnName, r.Kind)
	}
	sort.Strings(entries)
	if len(entries) <= maskedColumnsMaxListed {
		return entries
	}
	out := append([]string{}, entries[:maskedColumnsMaxListed]...)
	out = append(out, fmt.Sprintf("+%d more", len(entries)-maskedColumnsMaxListed))
	return out
}

// tabularColumn is run_query's own projection: rows arrive as FlatBuffers, so no JSON shape exists.

type tabularColumn struct {
	Name     string `json:"name"`
	DataType string `json:"dataType"`
}

// planEnvelope inlines `plan` in results; nil is omitted, as null could read as "found nothing".
type planEnvelope struct {
	Plan *planSummary `json:"plan,omitempty"`
	// Set directly, not via marshal; omitempty keeps the single-statement shape.
	AdditionalStatementResults int    `json:"additionalStatementResults,omitempty"`
	Note                       string `json:"note,omitempty"`
	// Hint names the next step when rows were cut at maxRows.
	Hint string `json:"hint,omitempty"`
}

// setAdditionalStatementResultsNote reaches every *Result type through planEnvelope.
func (e *planEnvelope) setAdditionalStatementResultsNote(extraPages int) {
	e.AdditionalStatementResults = extraPages
	e.Note = fmt.Sprintf(
		"this call ran %d additional statement(s) beyond the one shown here; only the first statement's result is returned",
		extraPages,
	)
}

type tabularResult struct {
	Kind           string          `json:"kind"`
	Columns        []tabularColumn `json:"columns"`
	Rows           [][]*string     `json:"rows"`
	RowCount       int             `json:"rowCount"`
	Returned       int             `json:"returned,omitempty"`
	TruncatedCells int             `json:"truncatedCells,omitempty"`
	Truncated      bool            `json:"truncated,omitempty"`
	// WithheldColumns names result columns dropped for unreviewed masking; never values.
	WithheldColumns []string `json:"withheldColumns,omitempty"`
	WithheldNote    string   `json:"withheldNote,omitempty"`
	planEnvelope
}

type documentEntry struct {
	ID   *string `json:"id"`
	Body *string `json:"body"`
}

type documentResult struct {
	Kind      string          `json:"kind"`
	Documents []documentEntry `json:"documents"`
	RowCount  int             `json:"rowCount"`
	Returned  int             `json:"returned,omitempty"`
	Truncated bool            `json:"truncated,omitempty"`
	planEnvelope
}

type keyValueEntry struct {
	Field *string `json:"field"`
	Value *string `json:"value"`
}

type keyValueResult struct {
	Kind        string          `json:"kind"`
	RedisType   string          `json:"redisType"`
	TTLMs       *int64          `json:"ttlMs,omitempty"`
	MemoryBytes *int64          `json:"memoryBytes,omitempty"`
	Entries     []keyValueEntry `json:"entries"`
	RowCount    int             `json:"rowCount"`
	Returned    int             `json:"returned,omitempty"`
	Truncated   bool            `json:"truncated,omitempty"`
	planEnvelope
}

type streamMessage struct {
	Key       *string `json:"key"`
	Timestamp *string `json:"timestamp"`
	Headers   *string `json:"headers"`
	Attrs     *string `json:"attrs"`
	Body      *string `json:"body"`
}

type streamResult struct {
	Kind      string          `json:"kind"`
	Messages  []streamMessage `json:"messages"`
	RowCount  int             `json:"rowCount"`
	Returned  int             `json:"returned,omitempty"`
	Truncated bool            `json:"truncated,omitempty"`
	planEnvelope
}

// cellAt returns row text, nil for SQL NULL; only page.IsNull separates NULL from "".
func cellAt(chunk page.Chunk, row int) *string {
	if page.IsNull(chunk, row) {
		return nil
	}
	text := page.CellText(chunk, row)
	return &text
}

// newColumnUnreviewedRefusedError refuses filtering or sorting on an unreviewed column.
func newColumnUnreviewedRefusedError(column string) string {
	return fmt.Sprintf(
		"this connection has a column the user has not reviewed for masking: %s. It cannot be filtered or sorted on until the user reviews it in the connection's Privacy tab",
		column,
	)
}

// renderPage projects one run_query page into a JSON envelope capped at maxRows. Masking applies to
// browse_table only, so nothing is masked here.
func renderPage(p page.Page, maxRows int, plan *planSummary) (any, error) {
	switch pg := p.(type) {
	case page.TabularPage:
		r := renderTabularPage(pg, maxRows, nil)
		r.Plan = plan
		r.Hint = cutHint(r.Returned, maxRows)
		return r, nil
	case page.DocumentPage:
		r := renderDocumentPage(pg, maxRows)
		r.Plan = plan
		r.Hint = cutHint(r.Returned, maxRows)
		return r, nil
	case page.KeyValuePage:
		r := renderKeyValuePage(pg, maxRows)
		r.Plan = plan
		r.Hint = cutHint(r.Returned, maxRows)
		return r, nil
	case page.StreamPage:
		r := renderStreamPage(pg, maxRows)
		r.Plan = plan
		r.Hint = cutHint(r.Returned, maxRows)
		return r, nil
	default:
		// Reachable only if a future adapter kind adds a page kind unhandled here.
		return nil, fmt.Errorf("dbmcp: render: unhandled page kind %T", p)
	}
}

// withAdditionalStatementResultsNote counts unrendered extra statements, so a trailing write does
// not run unseen.
func withAdditionalStatementResultsNote(rendered any, extraPages int) any {
	switch r := rendered.(type) {
	case tabularResult:
		r.setAdditionalStatementResultsNote(extraPages)
		return r
	case documentResult:
		r.setAdditionalStatementResultsNote(extraPages)
		return r
	case keyValueResult:
		r.setAdditionalStatementResultsNote(extraPages)
		return r
	case streamResult:
		r.setAdditionalStatementResultsNote(extraPages)
		return r
	default:
		// Unreached today; a future result type fails safe, no note.
		return rendered
	}
}

// returnedIfCut is the returned count only when rows were cut; else zero.
func returnedIfCut(rowCount, returned int) int {
	if returned < rowCount {
		return returned
	}
	return 0
}

// cutHint is the agent-facing next step after a maxRows cut.
func cutHint(returned, maxRows int) string {
	if returned == 0 {
		return ""
	}
	return fmt.Sprintf("stopped at maxRows %d: raise maxRows (max %d), filter, or aggregate", maxRows, runQueryMaxMaxRows)
}

func cappedReturned(rowCount, maxRows int) int {
	if rowCount > maxRows {
		return maxRows
	}
	return rowCount
}

// columnRules resolves columns against mk once: per column, never per row.
func columnRules(columns []page.ColumnDescriptor, mk *maskset) []*mask.Rule {
	if mk == nil || mk.Empty() {
		return nil
	}
	rules := make([]*mask.Rule, len(columns))
	matched := false
	for i, c := range columns {
		if r, ok := mk.RuleFor(c.Name); ok {
			rr := r
			rules[i] = &rr
			matched = true
		}
	}
	if !matched {
		return nil
	}
	return rules
}

// keptColumns splits the result columns into the indexes kept and the distinct names withheld.
func keptColumns(columns []page.ColumnDescriptor, mk *maskset) (keep []int, withheld []string) {
	keep = make([]int, 0, len(columns))
	seen := map[string]bool{}
	for i, c := range columns {
		lower := strings.ToLower(c.Name)
		if mk == nil || !mk.withheld[lower] {
			keep = append(keep, i)
			continue
		}
		if !seen[lower] {
			seen[lower] = true
			withheld = append(withheld, c.Name)
		}
	}
	return keep, withheld
}

// withheldNoteFor is the agent-facing reason a column is missing from a result.
func withheldNoteFor(n int) string {
	if n == 1 {
		return "1 column was withheld: it is new on this connection and the user has not reviewed its masking yet. The user has been notified. Do not try to read it another way."
	}
	return fmt.Sprintf("%d columns were withheld: they are new on this connection and the user has not reviewed their masking yet. The user has been notified. Do not try to read them another way.", n)
}

func renderTabularPage(pg page.TabularPage, maxRows int, mk *maskset) tabularResult {
	returned := cappedReturned(pg.RowCount, maxRows)
	keep, withheld := keptColumns(pg.Columns, mk)
	columns := make([]tabularColumn, len(keep))
	for k, i := range keep {
		c := pg.Columns[i]
		columns[k] = tabularColumn{Name: c.Name, DataType: c.DataType}
	}
	rules := columnRules(pg.Columns, mk)
	var masker *mask.Masker
	if rules != nil {
		masker = mk.Masker
		if masker == nil {
			masker = mask.New(nil)
		}
	}
	rows := make([][]*string, returned)
	for r := 0; r < returned; r++ {
		row := make([]*string, len(keep))
		for k, c := range keep {
			v := cellAt(pg.Chunks[c], r)
			if rules != nil && rules[c] != nil {
				v = masker.MaskNullable(*rules[c], v)
			}
			row[k] = v
		}
		rows[r] = row
	}
	res := tabularResult{
		Kind: "tabular", Columns: columns, Rows: rows,
		RowCount: pg.RowCount, Returned: returnedIfCut(pg.RowCount, returned), TruncatedCells: pg.TruncatedCells,
		Truncated: returned < pg.RowCount || pg.Position.Truncated,
	}
	if len(withheld) > 0 {
		res.WithheldColumns, res.WithheldNote = withheld, withheldNoteFor(len(withheld))
	}
	return res
}

// browsePaging is where a browse page sits.
type browsePaging struct {
	Offset     int  `json:"offset"`
	HasMore    bool `json:"hasMore"`
	NextOffset *int `json:"nextOffset,omitempty"`
	// Order is the effective sort, key tiebreaker included; StableOrder says pages cannot overlap.
	Order       []browseOrder `json:"order,omitempty"`
	StableOrder bool          `json:"stableOrder"`
	PagingNote  string        `json:"pagingNote,omitempty"`
}

// browseResult is browse_table's answer: the run_query tabular shape plus where the page sits.
type browseResult struct {
	tabularResult
	browsePaging
}

// browseDocumentsResult is browse_table's answer on MongoDB.
type browseDocumentsResult struct {
	documentResult
	// WithheldDocuments counts documents dropped because they could not be masked.
	WithheldDocuments int `json:"withheldDocuments,omitempty"`
	browsePaging
}

// browseCountResult is browse_table's answer to count: true.
type browseCountResult struct {
	Count int64        `json:"count"`
	Exact bool         `json:"exact"`
	Plan  *planSummary `json:"plan,omitempty"`
}

func pagingOf(p browsePlan, rowCount int, hasMore bool) browsePaging {
	res := browsePaging{Offset: p.offset, HasMore: hasMore, StableOrder: p.stable, PagingNote: p.pagingNote}
	if p.sort != nil {
		for _, term := range p.sort.Terms {
			res.Order = append(res.Order, browseOrder{Column: term.Column, Direction: term.Direction})
		}
	}
	if !hasMore {
		return res
	}
	next := p.offset + rowCount
	if next <= browseMaxOffset {
		res.NextOffset = &next
		return res
	}
	note := fmt.Sprintf("next offset passes %d: narrow the read with a filter on the key column, or use run_query where reads are allowed", browseMaxOffset)
	if p.stable && len(res.Order) == 1 {
		// A single key column makes gt or lt an exact keyset step.
		note = fmt.Sprintf("next offset passes %d: continue with a gt or lt filter on the last row's %s and offset 0", browseMaxOffset, res.Order[0].Column)
	}
	res.PagingNote = strings.TrimSpace(res.PagingNote + " " + note)
	return res
}

// renderBrowsePage renders one browse page.
func renderBrowsePage(pg page.TabularPage, p browsePlan, mk *maskset, plan *planSummary) browseResult {
	t := renderTabularPage(pg, p.limit, mk)
	t.Plan = plan
	if len(p.withheld) > 0 {
		t.WithheldColumns = append(append([]string(nil), p.withheld...), t.WithheldColumns...)
		t.WithheldNote = withheldNoteFor(len(t.WithheldColumns))
	}
	if len(p.nested) > 0 {
		t.Note = fmt.Sprintf("left out %s: nested values that masking cannot see inside", strings.Join(p.nested, ", "))
	}
	return browseResult{tabularResult: t, browsePaging: pagingOf(p, pg.RowCount, pg.Position.HasMore)}
}

// renderBrowseDocuments renders one MongoDB browse page. Under masking a document that is cut or
// cannot be parsed is dropped whole: its raw text could hold a masked value.
func renderBrowseDocuments(pg page.DocumentPage, p browsePlan, mk *maskset, plan *planSummary) browseDocumentsResult {
	docs := make([]documentEntry, 0, pg.RowCount)
	for r := 0; r < pg.RowCount; r++ {
		entry := documentEntry{ID: cellAt(pg.IDs, r), Body: cellAt(pg.Bodies, r)}
		if mk != nil {
			masked, ok := maskEntry(pg, r, entry, mk)
			if !ok {
				continue
			}
			entry = masked
		}
		docs = append(docs, entry)
	}
	res := browseDocumentsResult{
		documentResult:    documentResult{Kind: "document", Documents: docs, RowCount: pg.RowCount, Returned: returnedIfCut(pg.RowCount, len(docs))},
		WithheldDocuments: pg.RowCount - len(docs),
		browsePaging:      pagingOf(p, pg.RowCount, pg.Position.HasMore),
	}
	res.Plan = plan
	if res.WithheldDocuments > 0 {
		res.Note = fmt.Sprintf("%d document(s) withheld: too large or unreadable to mask. Name fewer fields in columns to shrink them.", res.WithheldDocuments)
	}
	return res
}

func maskEntry(pg page.DocumentPage, row int, entry documentEntry, mk *maskset) (documentEntry, bool) {
	if entry.ID == nil || entry.Body == nil || page.IsTruncated(pg.IDs, row) || page.IsTruncated(pg.Bodies, row) {
		return documentEntry{}, false
	}
	body, err := mk.Document(*entry.Body)
	if err != nil {
		return documentEntry{}, false
	}
	id, err := mk.DocumentID(*entry.ID)
	if err != nil {
		return documentEntry{}, false
	}
	return documentEntry{ID: &id, Body: &body}, true
}

func renderDocumentPage(pg page.DocumentPage, maxRows int) documentResult {
	returned := cappedReturned(pg.RowCount, maxRows)
	docs := make([]documentEntry, returned)
	for r := 0; r < returned; r++ {
		docs[r] = documentEntry{ID: cellAt(pg.IDs, r), Body: cellAt(pg.Bodies, r)}
	}
	return documentResult{Kind: "document", Documents: docs, RowCount: pg.RowCount, Returned: returnedIfCut(pg.RowCount, returned), Truncated: returned < pg.RowCount || pg.Position.Truncated}
}

func renderKeyValuePage(pg page.KeyValuePage, maxRows int) keyValueResult {
	returned := cappedReturned(pg.RowCount, maxRows)
	entries := make([]keyValueEntry, returned)
	for r := 0; r < returned; r++ {
		entries[r] = keyValueEntry{Field: cellAt(pg.Fields, r), Value: cellAt(pg.Values, r)}
	}
	return keyValueResult{
		Kind: "keyvalue", RedisType: pg.RedisType, TTLMs: pg.TTLMs, MemoryBytes: pg.MemoryBytes,
		Entries: entries, RowCount: pg.RowCount, Returned: returnedIfCut(pg.RowCount, returned), Truncated: returned < pg.RowCount || pg.Position.Truncated,
	}
}

func renderStreamPage(pg page.StreamPage, maxRows int) streamResult {
	returned := cappedReturned(pg.RowCount, maxRows)
	messages := make([]streamMessage, returned)
	for r := 0; r < returned; r++ {
		messages[r] = streamMessage{
			Key: cellAt(pg.Keys, r), Timestamp: cellAt(pg.Timestamps, r),
			Headers: cellAt(pg.Headers, r), Attrs: cellAt(pg.Attrs, r), Body: cellAt(pg.Bodies, r),
		}
	}
	return streamResult{Kind: "stream", Messages: messages, RowCount: pg.RowCount, Returned: returnedIfCut(pg.RowCount, returned), Truncated: returned < pg.RowCount || pg.Position.Truncated}
}
