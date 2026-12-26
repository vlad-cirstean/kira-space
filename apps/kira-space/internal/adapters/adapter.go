// Package adapters holds the Adapter contract, the Caps declaration the UI reads, the closed
// error-code set and shared SQL helpers.
//
// Rules for every adapter:
//  1. Import nothing from wails, internal/bridge or internal/shell.
//  2. Server-talking methods take a context.Context and honour cancellation.
//  3. op.SetCommand() runs before the statement is issued, so a cancelled op shows what it ran.
//  4. Errors are *adapters.Error with a closed-set code and the server message verbatim.
//  5. Children() returns an empty slice for a leaf, never an error.
//  6. One instance per connections row; live.go owns the map.
//  7. Read() and Count() quote identifiers via quoteIdent; each came from a catalog query this op.
//  8. Pages come from internal/page's builders.
package adapters

import (
	"context"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Adapter is the contract every engine implements.
type Adapter interface {
	Kind() string
	Caps() Caps

	Connect(ctx context.Context, cfg model.ResolvedConnectionConfig, op *OpCtx) (ConnectInfo, error)
	Disconnect(ctx context.Context) error

	// Children returns one lazy tree level. path.Segments is empty for the connection root.
	Children(ctx context.Context, path model.NodePath, op *OpCtx) (TreeChildren, error)

	// Describe returns columns, PK, FK, inbound FK and indexes for one object.
	Describe(ctx context.Context, path model.NodePath, op *OpCtx) (model.ObjectMeta, error)

	// SchemaColumns returns each relation's columns in one round trip, for completion and hover;
	// nothing else.
	SchemaColumns(ctx context.Context, path model.NodePath, op *OpCtx) ([]model.RelationColumns, error)

	// Definition returns executable statements for SQL, a JSON document for Mongo; gated by
	// Caps().Definition.
	Definition(ctx context.Context, path model.NodePath, op *OpCtx) (model.ObjectDefinition, error)

	// Cancel forwards a cancel to an in-flight op; false when unknown or refused, never errors.
	Cancel(ctx context.Context, opID string) (bool, error)

	// Read returns one page of rows. Shape depends on Caps().DefaultPageKind.
	Read(ctx context.Context, req ReadRequest, op *OpCtx) (page.Page, error)

	// Count returns a row count; Exact is false when only estimated.
	Count(ctx context.Context, req CountRequest, op *OpCtx) (CountResult, error)

	// Preview never executes or touches the network; it returns an error, not a panic.
	Preview(plan model.MutationPlan) ([]string, error)

	// Mutate commits a change set in one transaction (validate, delete, update, insert);
	// E_UNSUPPORTED if read-only.
	Mutate(ctx context.Context, plan model.MutationPlan, op *OpCtx) (model.MutationResult, error)

	// Execute runs req.Statements in order on one connection as one op-log row, all-or-nothing;
	// each Page stops at ConsoleCapFor(req).
	Execute(ctx context.Context, req model.ConsoleRequest, op *OpCtx) ([]page.Page, error)

	// DownloadObject streams an object into req.DestPath, even read-only; no file remains on cancel
	// or failure.
	DownloadObject(ctx context.Context, req model.ObjectDownloadRequest, op *OpCtx) (model.ObjectTransferResult, error)

	// KeyTypes answers each path's value type in order; gated by Caps().KeyTypes, else
	// E_UNSUPPORTED.
	KeyTypes(ctx context.Context, paths []model.NodePath, op *OpCtx) ([]string, error)
}

// Deps is the adapter's injected logger.
type Deps struct {
	Log func(level, message string) // "info" | "warn" | "error"
}

// ConnectInfo is the server version and details Connect reports.
type ConnectInfo struct {
	ServerVersion string            `json:"serverVersion"`
	Details       map[string]string `json:"details,omitempty"`
}

// ReadRequest asks for one page of a node's rows.
type ReadRequest struct {
	Path       model.NodePath
	Projection []string // nil = every column
	Filter     *string
	Sort       *model.SortSpec
	PageSize   int // already validated <= page.MaxPageSize at the dispatcher boundary
	Cursor     model.PageCursor
	// Conditions are ANDed after Filter. Values bind as parameters, never as SQL text.
	Conditions []model.Condition
	// NoImplicitOrder adds no tiebreaker and no default sort: their order could show a masked key.
	NoImplicitOrder bool
	// StatementTimeout bounds the read on engines with a session mechanism; zero means none.
	StatementTimeout time.Duration
}

// CountRequest asks for the row count of a node.
type CountRequest struct {
	Path   model.NodePath
	Filter *string
	// Conditions are ANDed after Filter, bound as parameters.
	Conditions []model.Condition
	// StatementTimeout bounds the count on engines with a session mechanism; zero means none.
	StatementTimeout time.Duration
}

// CountResult is a row count; Exact is false for an estimate.
type CountResult struct {
	Value int64
	Exact bool
}

// TreeChildren is one lazy tree level; Truncated means the adapter hit its round budget.
type TreeChildren struct {
	Nodes     []model.TreeNode
	Truncated *bool
}

// Progress reports an op's message with done and total counts.
type Progress struct {
	Message string
	Done    *int
	Total   *int
}

// OpCtx is the op-scoped state an adapter records; cancellation rides the ctx.
type OpCtx struct {
	OpID       string
	OnProgress func(Progress)

	mu      sync.Mutex
	command string
	rows    *int
	path    *string
	tx      TxState
}

// TxState is what an engine reports about the session's transaction after a console batch.
type TxState uint8

const (
	// TxUnknown: the engine does not report it (MySQL); the renderer reads the statements.
	TxUnknown TxState = iota
	TxIdle
	TxOpen
)

// SetTransaction records the session's transaction state once a console batch settles.
func (c *OpCtx) SetTransaction(s TxState) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.tx = s
}

// Transaction returns the state SetTransaction recorded, TxUnknown if none.
func (c *OpCtx) Transaction() TxState {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.tx
}

// NewOpCtx constructs an OpCtx for opID.
func NewOpCtx(opID string) *OpCtx {
	return &OpCtx{OpID: opID}
}

// SetCommand records the exact statement about to run (Adapter rule 3).
func (c *OpCtx) SetCommand(text string) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.command = text
}

// SetRows records the number of rows an operation touched, for the op-log.
func (c *OpCtx) SetRows(n int) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.rows = &n
}

// Command returns the most recently set command text.
func (c *OpCtx) Command() string {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.command
}

// Rows returns the most recently set row count, or nil if none was ever set.
func (c *OpCtx) Rows() *int {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.rows
}

// SetPath records the batch's console path so the Operations panel re-run reopens there.
func (c *OpCtx) SetPath(path string) {
	c.mu.Lock()
	defer c.mu.Unlock()
	c.path = &path
}

// Path returns the most recently set path, or nil if none was ever set.
func (c *OpCtx) Path() *string {
	c.mu.Lock()
	defer c.mu.Unlock()
	return c.path
}
