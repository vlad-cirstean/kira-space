package adapters

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// RelationalPageArgs is what readPage prologues differ on beyond their shared columns, projection,
// sort and cursor.
type RelationalPageArgs struct {
	Columns    []model.ColumnMeta
	Projection []string
	PrimaryKey []string
	UniqueKeys [][]string
	// ExtraTiebreaker applies only without PrimaryKey or UniqueKeys: sqlite's RowidColumn fallback;
	// nil elsewhere.
	ExtraTiebreaker []string
	Sort            *model.SortSpec
	CursorMode      string
	// NoImplicitOrder is ReadRequest's: no tiebreaker, so no keyset either.
	NoImplicitOrder bool
	// ResolveHidden resolves a tiebreaker column outside target.Columns (sqlite's synthetic rowid);
	// nil elsewhere.
	ResolveHidden func(name string) (model.ColumnMeta, error)
	TypeClassFor  func(dataType string) page.TypeClass
	// GeneratedFor reports each column's Generated flag; only sqlite detects it, others return
	// false.
	GeneratedFor func(name string) bool
	QuoteIdent   func(string) string
	// Fingerprint is the adapter-specific struct (its Path type differs) passed to
	// RequestFingerprint.
	Fingerprint any
}

// RelationalPagePlan is the prologue's output: everything readPage needs before it starts
// assembling dialect-specific SQL text.
type RelationalPagePlan struct {
	ProjectedColumns []model.ColumnMeta
	Order            EffectiveOrder
	Fetch            FetchColumns
	Columns          []page.ColumnDescriptor
	Fingerprint      string
	ReverseRows      bool
	OrderBySQL       string
	WantsKeyset      bool
	// IsBinaryColumn reports binary-typed columns in Fetch.Columns, hidden tiebreakers included.
	IsBinaryColumn func(name string) bool
}

// PlanRelationalPage runs the shared readPage prologue: tiebreaker, order, keyset assertion,
// columns, fingerprint, ORDER BY.
func PlanRelationalPage(args RelationalPageArgs) (RelationalPagePlan, error) {
	projectedColumns, err := ResolveProjection(args.Columns, args.Projection)
	if err != nil {
		return RelationalPagePlan{}, err
	}

	var tiebreaker []string
	if !args.NoImplicitOrder {
		tiebreaker = selectTiebreaker(args.PrimaryKey, args.UniqueKeys, args.ExtraTiebreaker)
	}
	order, err := ComputeEffectiveOrder(args.Sort, args.Columns, tiebreaker)
	if err != nil {
		return RelationalPagePlan{}, err
	}

	isTextSort := args.Sort != nil && args.Sort.Kind == "text"
	wantsKeyset := args.CursorMode == "after" || args.CursorMode == "before"
	if err := AssertKeysetSupported(wantsKeyset, isTextSort, order.KeysetEligible); err != nil {
		return RelationalPagePlan{}, err
	}

	// Tiebreaker columns are fetched even when not projected: next/prev tokens need their values.
	fetch, err := ResolveFetchColumns(projectedColumns, args.Columns, order, args.ResolveHidden)
	if err != nil {
		return RelationalPagePlan{}, err
	}

	columns := make([]page.ColumnDescriptor, len(projectedColumns))
	for i, c := range projectedColumns {
		columns[i] = page.ColumnDescriptor{
			Name: c.Name, DataType: c.DataType, TypeClass: args.TypeClassFor(c.DataType),
			Nullable: c.Nullable, IsPrimaryKey: c.IsPrimaryKey,
			Generated: args.GeneratedFor(c.Name),
		}
	}

	// Key columns are in the token, so a rebuilt table refuses an old one.
	fingerprint := RequestFingerprint(struct {
		Request any      `json:"request"`
		Keyset  []string `json:"keyset"`
	}{args.Fingerprint, order.KeysetColumns})

	// "before" flips ORDER BY to fetch rows preceding the boundary, then reverses to display order.
	reverseRows := args.CursorMode == "before" && order.KeysetEligible
	orderBySQL := BuildScanOrderBy(args.Sort, order, reverseRows, args.QuoteIdent)

	return RelationalPagePlan{
		ProjectedColumns: projectedColumns,
		Order:            order,
		Fetch:            fetch,
		Columns:          columns,
		Fingerprint:      fingerprint,
		ReverseRows:      reverseRows,
		OrderBySQL:       orderBySQL,
		WantsKeyset:      wantsKeyset,
		IsBinaryColumn:   BinaryColumnsOf(fetch.Columns, args.TypeClassFor),
	}, nil
}

// RelationalFingerprint is the shared Fingerprint literal; only Path's type differs, hence the
// parameter.
type RelationalFingerprint[P any] struct {
	Path       P               `json:"path"`
	Projection []string        `json:"projection"`
	Filter     *string         `json:"filter"`
	Sort       *model.SortSpec `json:"sort"`
	PageSize   int             `json:"pageSize"`
	// Conditions keeps a conditioned page out of an unconditioned one's token space.
	Conditions []model.Condition `json:"conditions,omitempty"`
}

// KeysetPageCollector is the shared post-stream bookkeeping: row count, ReverseRows swap,
// BuildKeysetPosition, builder.Finish.
type KeysetPageCollector struct {
	RowCount    int
	ProbedExtra bool
}

// Track counts one streamed row against pageSize; false once pageSize is exceeded (the probe row).
func (c *KeysetPageCollector) Track(pageSize int) bool {
	c.RowCount++
	if c.RowCount > pageSize {
		c.ProbedExtra = true
		return false
	}
	return true
}

// Finish applies plan.ReverseRows, then builds the KeysetPosition and finishes builder.
func (c *KeysetPageCollector) Finish(
	builder *page.TabularPageBuilder, plan RelationalPagePlan, req ReadReq, fetch FetchColumns,
	order EffectiveOrder, swapEdges func(), cellAt func(row, col int) *string,
) (page.TabularPage, error) {
	if plan.ReverseRows {
		builder.Reverse()
		swapEdges()
	}
	displayRowCount := c.RowCount
	if c.ProbedExtra {
		displayRowCount--
	}

	position, err := BuildKeysetPosition(KeysetPositionArgs{
		Cursor: req.Cursor, PageSize: req.PageSize, DisplayRowCount: displayRowCount,
		ProbedExtra: c.ProbedExtra, Order: order, KeysetColumnIdx: fetch.KeysetColumnIdx,
		Fingerprint: plan.Fingerprint,
		CellAt:      cellAt,
	})
	if err != nil {
		return page.TabularPage{}, err
	}
	return builder.Finish(position), nil
}

// MarkNested flags columns whose values hold other values, which masking by column name cannot
// reach.
func MarkNested(columns []model.ColumnMeta, typeClassFor func(string) page.TypeClass) {
	for i := range columns {
		switch typeClassFor(columns[i].DataType) {
		case page.TypeClassJSON, page.TypeClassOther:
			columns[i].Nested = true
		}
	}
}

// selectTiebreaker picks primary key, else first unique key, else the caller's extra (sqlite
// rowid).
func selectTiebreaker(primaryKey []string, uniqueKeys [][]string, extra []string) []string {
	switch {
	case primaryKey != nil:
		return primaryKey
	case len(uniqueKeys) > 0:
		return uniqueKeys[0]
	case extra != nil:
		return extra
	default:
		return nil
	}
}
