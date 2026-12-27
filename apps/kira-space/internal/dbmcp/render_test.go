package dbmcp

import (
	"encoding/json"
	"errors"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mask"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// TestRenderTabularPageNullVersusEmptyString checks NULL and "" share Offsets, told apart by
// page.IsNull.
func TestRenderTabularPageNullVersusEmptyString(t *testing.T) {
	b := page.NewTabularPageBuilder([]page.ColumnDescriptor{
		{Name: "id", DataType: "int4", TypeClass: page.TypeClassNumber},
		{Name: "note", DataType: "text", TypeClass: page.TypeClassText},
	})
	one := "1"
	empty := ""
	if err := b.AppendRow([]*string{&one, &empty}); err != nil {
		t.Fatalf("AppendRow (empty string row): %v", err)
	}
	if err := b.AppendRow([]*string{nil, nil}); err != nil {
		t.Fatalf("AppendRow (NULL row): %v", err)
	}
	pg := b.Finish(page.UnpagedPosition(2))

	rendered := renderTabularPage(pg, 200, nil)
	if rendered.Kind != "tabular" {
		t.Fatalf("Kind = %q, want tabular", rendered.Kind)
	}
	if len(rendered.Rows) != 2 {
		t.Fatalf("len(Rows) = %d, want 2", len(rendered.Rows))
	}

	// Row 0: an explicit empty string, not NULL.
	if rendered.Rows[0][1] == nil {
		t.Fatal("row 0 col 1 (empty string) rendered as NULL, want a non-nil pointer to \"\"")
	}
	if *rendered.Rows[0][1] != "" {
		t.Fatalf("row 0 col 1 = %q, want empty string", *rendered.Rows[0][1])
	}

	// Row 1: a genuine NULL in both columns.
	if rendered.Rows[1][0] != nil {
		t.Fatalf("row 1 col 0 (NULL) rendered as %q, want nil", *rendered.Rows[1][0])
	}
	if rendered.Rows[1][1] != nil {
		t.Fatalf("row 1 col 1 (NULL) rendered as %q, want nil", *rendered.Rows[1][1])
	}
}

// TestRenderTabularPageTruncation: maxRows caps rows and TruncatedCells surfaces clipped values.
func TestRenderTabularPageTruncation(t *testing.T) {
	b := page.NewTabularPageBuilder([]page.ColumnDescriptor{
		{Name: "v", DataType: "text", TypeClass: page.TypeClassText},
	})
	huge := make([]byte, page.MaxCellBytes+10)
	for i := range huge {
		huge[i] = 'x'
	}
	hugeStr := string(huge)
	if err := b.AppendRow([]*string{&hugeStr}); err != nil {
		t.Fatalf("AppendRow: %v", err)
	}
	for i := 0; i < 3; i++ {
		v := "small"
		if err := b.AppendRow([]*string{&v}); err != nil {
			t.Fatalf("AppendRow: %v", err)
		}
	}
	pg := b.Finish(page.UnpagedPosition(4))
	if pg.TruncatedCells == 0 {
		t.Fatal("builder did not truncate the oversized cell — test setup is wrong, not the code under test")
	}

	rendered := renderTabularPage(pg, 2, nil)
	if rendered.RowCount != 4 {
		t.Fatalf("RowCount = %d, want 4 (the full result, not the capped one)", rendered.RowCount)
	}
	if rendered.Returned != 2 {
		t.Fatalf("Returned = %d, want 2 (capped by maxRows)", rendered.Returned)
	}
	if len(rendered.Rows) != 2 {
		t.Fatalf("len(Rows) = %d, want 2", len(rendered.Rows))
	}
	if !rendered.Truncated {
		t.Fatal("Truncated = false, want true (Returned < RowCount)")
	}
	if rendered.TruncatedCells != pg.TruncatedCells {
		t.Fatalf("TruncatedCells = %d, want %d (the builder's own count, verbatim)", rendered.TruncatedCells, pg.TruncatedCells)
	}
}

func TestRenderDocumentPage(t *testing.T) {
	b := page.NewDocumentPageBuilder(false)
	b.Push("id-1", `{"a":1}`)
	b.Push("id-2", `{"b":2}`)
	pg := b.Finish(page.UnpagedPosition(2))

	rendered := renderDocumentPage(pg, 200)
	if rendered.Kind != "document" {
		t.Fatalf("Kind = %q, want document", rendered.Kind)
	}
	if len(rendered.Documents) != 2 {
		t.Fatalf("len(Documents) = %d, want 2", len(rendered.Documents))
	}
	if rendered.Documents[0].ID == nil || *rendered.Documents[0].ID != "id-1" {
		t.Fatalf("Documents[0].ID = %v, want \"id-1\"", rendered.Documents[0].ID)
	}
	if rendered.Documents[1].Body == nil || *rendered.Documents[1].Body != `{"b":2}` {
		t.Fatalf("Documents[1].Body = %v, want {\"b\":2}", rendered.Documents[1].Body)
	}
}

func TestRenderKeyValuePage(t *testing.T) {
	ttl := int64(1000)
	mem := int64(2048)
	b := page.NewKeyValuePageBuilder("hash", &ttl, &mem, false)
	b.Push("field1", "value1")
	pg := b.Finish(page.UnpagedPosition(1))

	rendered := renderKeyValuePage(pg, 200)
	if rendered.Kind != "keyvalue" {
		t.Fatalf("Kind = %q, want keyvalue", rendered.Kind)
	}
	if rendered.RedisType != "hash" {
		t.Fatalf("RedisType = %q, want hash", rendered.RedisType)
	}
	if rendered.TTLMs == nil || *rendered.TTLMs != 1000 {
		t.Fatalf("TTLMs = %v, want 1000", rendered.TTLMs)
	}
	if len(rendered.Entries) != 1 || *rendered.Entries[0].Field != "field1" || *rendered.Entries[0].Value != "value1" {
		t.Fatalf("Entries = %+v, want one {field1 value1}", rendered.Entries)
	}
}

func TestRenderStreamPage(t *testing.T) {
	b := page.NewStreamPageBuilder(nil)
	key := "k1"
	ts := "2024-01-01T00:00:00Z"
	payload := "payload"
	b.Push(page.StreamRow{Key: &key, Headers: "{}", Attrs: "{}", Timestamp: &ts, Body: &payload})
	pg := b.Finish(page.UnpagedPosition(1))

	rendered := renderStreamPage(pg, 200)
	if rendered.Kind != "stream" {
		t.Fatalf("Kind = %q, want stream", rendered.Kind)
	}
	if len(rendered.Messages) != 1 {
		t.Fatalf("len(Messages) = %d, want 1", len(rendered.Messages))
	}
	msg := rendered.Messages[0]
	if msg.Key == nil || *msg.Key != "k1" {
		t.Fatalf("Messages[0].Key = %v, want k1", msg.Key)
	}
	if msg.Body == nil || *msg.Body != "payload" {
		t.Fatalf("Messages[0].Body = %v, want payload", msg.Body)
	}
}

func TestRenderPageDispatchesByKind(t *testing.T) {
	tb := page.NewTabularPageBuilder(nil)
	tabular := tb.Finish(page.UnpagedPosition(0))
	if _, err := renderPage(tabular, 200, nil); err != nil {
		t.Fatalf("renderPage(TabularPage): %v", err)
	}

	db := page.NewDocumentPageBuilder(false)
	doc := db.Finish(page.UnpagedPosition(0))
	if _, err := renderPage(doc, 200, nil); err != nil {
		t.Fatalf("renderPage(DocumentPage): %v", err)
	}

	kvb := page.NewKeyValuePageBuilder("string", nil, nil, false)
	kv := kvb.Finish(page.UnpagedPosition(0))
	if _, err := renderPage(kv, 200, nil); err != nil {
		t.Fatalf("renderPage(KeyValuePage): %v", err)
	}

	sb := page.NewStreamPageBuilder(nil)
	stream := sb.Finish(page.UnpagedPosition(0))
	if _, err := renderPage(stream, 200, nil); err != nil {
		t.Fatalf("renderPage(StreamPage): %v", err)
	}

	if _, err := renderPage(unknownPage{}, 200, nil); err == nil {
		t.Fatal("renderPage(unrecognised kind) = nil error, want an error naming the unhandled type")
	}
}

// unknownPage is a page.Page of no known kind, exercising renderPage's default arm.
type unknownPage struct{}

func (unknownPage) PageKind() page.PageKind { return page.PageKind("unknown") }
func (unknownPage) Size() int               { return 0 }
func (unknownPage) Rows() int               { return 0 }

func TestColumnRulesResolvesOncePerColumn(t *testing.T) {
	columns := []page.ColumnDescriptor{
		{Name: "id", DataType: "int4", TypeClass: page.TypeClassNumber},
		{Name: "Email", DataType: "text", TypeClass: page.TypeClassText},
		{Name: "note", DataType: "text", TypeClass: page.TypeClassText},
	}
	set := mask.Set{Masker: mask.New(nil), Rules: map[string]mask.Rule{
		"email": {Kind: mask.KindRedact},
	}}
	rules := columnRules(columns, &maskset{Set: set})
	if len(rules) != 3 {
		t.Fatalf("columnRules len = %d, want 3 (index-aligned with columns)", len(rules))
	}
	if rules[0] != nil {
		t.Fatalf("rules[0] (id, no rule) = %+v, want nil", rules[0])
	}
	if rules[1] == nil || rules[1].Kind != mask.KindRedact {
		t.Fatalf("rules[1] (Email, matches lowercase rule \"email\") = %+v, want a redact rule", rules[1])
	}
	if rules[2] != nil {
		t.Fatalf("rules[2] (note, no rule) = %+v, want nil", rules[2])
	}

	if got := columnRules(columns, nil); got != nil {
		t.Fatalf("columnRules(nil Set) = %+v, want nil", got)
	}
	empty := mask.Set{}
	if got := columnRules(columns, &maskset{Set: empty}); got != nil {
		t.Fatalf("columnRules(empty Set) = %+v, want nil", got)
	}
}

// TestRenderTabularPageMasksEveryRowByColumn checks the per-column resolve masks every row.
func TestRenderTabularPageMasksEveryRowByColumn(t *testing.T) {
	b := page.NewTabularPageBuilder([]page.ColumnDescriptor{
		{Name: "id", DataType: "int4", TypeClass: page.TypeClassNumber},
		{Name: "email", DataType: "text", TypeClass: page.TypeClassText},
	})
	for i := 0; i < 5; i++ {
		id := "1"
		email := "person@example.com"
		if err := b.AppendRow([]*string{&id, &email}); err != nil {
			t.Fatalf("AppendRow: %v", err)
		}
	}
	pg := b.Finish(page.UnpagedPosition(5))
	set := mask.Set{Masker: mask.New(nil), Rules: map[string]mask.Rule{"email": {Kind: mask.KindRedact}}}

	rendered := renderTabularPage(pg, 200, &maskset{Set: set})
	for r, row := range rendered.Rows {
		if row[0] == nil || *row[0] != "1" {
			t.Fatalf("row %d col 0 (unmasked) = %v, want unchanged \"1\"", r, row[0])
		}
		if row[1] == nil || *row[1] != "[redacted]" {
			t.Fatalf("row %d col 1 (masked) = %v, want \"[redacted]\"", r, row[1])
		}
	}
}

func TestRenderTabularPageNullPassesThroughUnmasked(t *testing.T) {
	b := page.NewTabularPageBuilder([]page.ColumnDescriptor{
		{Name: "email", DataType: "text", TypeClass: page.TypeClassText},
	})
	if err := b.AppendRow([]*string{nil}); err != nil {
		t.Fatalf("AppendRow: %v", err)
	}
	pg := b.Finish(page.UnpagedPosition(1))
	set := mask.Set{Masker: mask.New(nil), Rules: map[string]mask.Rule{"email": {Kind: mask.KindRedact}}}

	rendered := renderTabularPage(pg, 200, &maskset{Set: set})
	if rendered.Rows[0][0] != nil {
		t.Fatalf("NULL cell in a masked column rendered as %q, want nil (NULL untouched)", *rendered.Rows[0][0])
	}
}

func TestMaskedToolErrorWithholdsAdapterMessage(t *testing.T) {
	leaky := adapters.New(adapters.CodeQuery, `invalid input syntax for type integer: "person@example.com"`, nil)

	result, _, err := maskedToolError(leaky)
	if err != nil {
		t.Fatalf("maskedToolError(adapter error) returned a Go error %v, want an IsError result (nil error)", err)
	}
	if !result.IsError {
		t.Fatal("maskedToolError(adapter error).IsError = false, want true")
	}
	text := result.Content[0].(*mcp.TextContent).Text
	if strings.Contains(text, "person@example.com") {
		t.Fatalf("maskedToolError leaked the adapter's raw message: %q", text)
	}
	if !strings.Contains(text, string(adapters.CodeQuery)) {
		t.Fatalf("maskedToolError dropped the error code: %q", text)
	}

	// A genuine internal fault stays a bare Go error: no adapter message to withhold.
	internal := errors.New("dbmcp: something else entirely")
	if _, _, err := maskedToolError(internal); err == nil {
		t.Fatal("maskedToolError(internal fault) = nil error, want the original error returned")
	}
}

func TestWithAdditionalStatementResultsNoteAddsCountWithoutLosingFields(t *testing.T) {
	b := page.NewTabularPageBuilder([]page.ColumnDescriptor{
		{Name: "id", DataType: "int4", TypeClass: page.TypeClassNumber},
	})
	one := "1"
	if err := b.AppendRow([]*string{&one}); err != nil {
		t.Fatalf("AppendRow: %v", err)
	}
	pg := b.Finish(page.UnpagedPosition(1))

	rendered := renderTabularPage(pg, 10, nil)

	got := withAdditionalStatementResultsNote(rendered, 2)
	tr, ok := got.(tabularResult)
	if !ok {
		t.Fatalf("withAdditionalStatementResultsNote returned %T, want tabularResult", got)
	}
	if tr.Kind != "tabular" {
		t.Fatalf("lost the original result's own fields: %+v", tr)
	}
	if tr.RowCount != 1 || len(tr.Rows) != 1 {
		t.Fatalf("lost the original result's own row fields: %+v", tr)
	}
	if tr.AdditionalStatementResults != 2 {
		t.Fatalf("AdditionalStatementResults = %d, want 2", tr.AdditionalStatementResults)
	}
	if !strings.Contains(tr.Note, "2 additional statement") {
		t.Fatalf("Note = %q, want it to mention 2 additional statements", tr.Note)
	}

	// The JSON wire shape carries both fields, not just the Go struct.
	encoded, err := json.Marshal(tr)
	if err != nil {
		t.Fatalf("json.Marshal: %v", err)
	}
	var wire map[string]any
	if err := json.Unmarshal(encoded, &wire); err != nil {
		t.Fatalf("json.Unmarshal: %v", err)
	}
	if n, ok := wire["additionalStatementResults"].(float64); !ok || n != 2 {
		t.Fatalf("wire additionalStatementResults = %v, want 2", wire["additionalStatementResults"])
	}
	if note, ok := wire["note"].(string); !ok || !strings.Contains(note, "2 additional statement") {
		t.Fatalf("wire note = %v, want it to mention 2 additional statements", wire["note"])
	}
}

func TestRenderTabularPageWithheldColumns(t *testing.T) {
	mk := &maskset{
		Set:      mask.Set{Masker: mask.New(nil), Rules: map[string]mask.Rule{"email": {Kind: mask.KindRedact}}},
		withheld: map[string]bool{"secret": true},
	}
	cols := []page.ColumnDescriptor{
		{Name: "id", DataType: "int4", TypeClass: page.TypeClassNumber},
		{Name: "email", DataType: "text", TypeClass: page.TypeClassText},
		{Name: "secret", DataType: "text", TypeClass: page.TypeClassText},
	}
	build := func(names ...string) page.TabularPage {
		var use []page.ColumnDescriptor
		row := []*string{}
		for _, n := range names {
			for _, c := range cols {
				if c.Name == n {
					use = append(use, c)
					v := "x"
					row = append(row, &v)
				}
			}
		}
		b := page.NewTabularPageBuilder(use)
		if err := b.AppendRow(row); err != nil {
			t.Fatalf("AppendRow: %v", err)
		}
		return b.Finish(page.UnpagedPosition(1))
	}

	res := renderTabularPage(build("id", "email", "secret"), 200, mk)
	if len(res.Columns) != 2 || len(res.WithheldColumns) != 1 || res.WithheldColumns[0] != "secret" || res.WithheldNote == "" {
		t.Fatalf("columns=%d withheld=%v note=%q, want secret dropped with a note", len(res.Columns), res.WithheldColumns, res.WithheldNote)
	}
	if c := res.Rows[0][1]; c != nil && *c == "x" {
		t.Fatalf("masked column still carries its value: %v", res.Rows[0])
	}
}
