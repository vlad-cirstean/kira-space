// Package adapters holds the Adapter contract, the Caps declaration the UI reads instead of kind checks,
// the closed error-code set and SQL helpers shared by four adapters.
//
// Rules for every adapter:
//  1. Import nothing from wails, internal/bridge or internal/shell.
//  2. Server-talking methods take a context.Context and honour cancellation.
//  3. op.SetCommand() runs before the statement is issued, so a cancelled op shows what it ran.
//  4. Errors are *adapters.Error with a closed-set code and the server message verbatim.
//  5. Children() returns an empty slice for a leaf, never an error.
//  6. One instance per connections row; live.go owns the map.
//  7. Read() and Count() quote identifiers via quoteIdent; every identifier came from a catalog query in
//
// the same op.
//  8. Pages come from internal/page's builders.
package adapters

import (
	"context"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Adapter is the Go analogue of adapter.ts's Adapter interface, method for method.
type Adapter interface {
	Kind() string
	Caps() Caps

	Connect(ctx context.Context, cfg model.ResolvedConnectionConfig, op *OpCtx) (ConnectInfo, error)
	Disconnect(ctx context.Context) error

	// Children returns one lazy tree level. path.Segments is empty for the connection root.
	Children(ctx context.Context, path model.NodePath, op *OpCtx) (TreeChildren, error)

	// Describe returns columns, PK, FK, inbound FK, and indexes for one object. Feeds the L1 cache.
	Describe(ctx context.Context, path model.NodePath, op *OpCtx) (model.ObjectMeta, error)

	// SchemaColumns returns every relation of a container with its columns in one round trip, for
	// completion, diagnostics and hover. No indexes, foreign keys, estimates or comments.
	SchemaColumns(ctx context.Context, path model.NodePath, op *OpCtx) ([]model.RelationColumns, error)

	// Definition returns the object's definition: executable statements for a SQL engine, a JSON
	// document for Mongo. Gated by Caps().Definition.
	Definition(ctx context.Context, path model.NodePath, op *OpCtx) (model.ObjectDefinition, error)

	// Cancel forwards a cancel for an in-flight op. Reports false when unknown or refused; never errors for
	// "already finished".
	Cancel(ctx context.Context, opID string) (bool, error)

	// Read returns one page of rows. Shape depends on Caps().DefaultPageKind.
	Read(ctx context.Context, req ReadRequest, op *OpCtx) (page.Page, error)

	// Count returns a row count. Exact is false when the adapter can only estimate
	// (Caps().ExactCount == false).
	Count(ctx context.Context, req CountRequest, op *OpCtx) (CountResult, error)

	// Preview never executes or touches the network; it returns an error, not a panic. Gated by
	// Caps.Writable.
	Preview(plan model.MutationPlan) ([]string, error)

	// Mutate commits a pending-change set in one transaction: fresh catalog validation, then delete,
	// update, insert. E_UNSUPPORTED if read-only.
	Mutate(ctx context.Context, plan model.MutationPlan, op *OpCtx) (model.MutationResult, error)

	// Execute runs req.Statements in order on one connection, one op-log row. All-or-nothing; one Page per statement.
	// Each Page stops at ConsoleCapFor(req); Position.Truncated reports at least one more row.
	Execute(ctx context.Context, req model.ConsoleRequest, op *OpCtx) ([]page.Page, error)

	// DownloadObject streams one object into req.DestPath. A read, so never blocked by read-only. Honours
	// ctx and leaves no file on cancel or failure.
	DownloadObject(ctx context.Context, req model.ObjectDownloadRequest, op *OpCtx) (model.ObjectTransferResult, error)

	// KeyTypes answers each path's engine-level value type, in the order given. Gated by
	// Caps().KeyTypes; every adapter with that flag false returns E_UNSUPPORTED.
	KeyTypes(ctx context.Context, paths []model.NodePath, op *OpCtx) ([]string, error)
}

// Deps is the Go analogue of adapter.ts's AdapterDeps.
type Deps struct {
	Log func(level, message string) // "info" | "warn" | "error"
}

// ConnectInfo is the Go analogue of adapter.ts's ConnectInfo.
type ConnectInfo struct {
	ServerVersion string            `json:"serverVersion"`
	Details       map[string]string `json:"details,omitempty"`
}

// ReadRequest is the Go analogue of adapter.ts's ReadRequest.
type ReadRequest struct {
	Path       model.NodePath
	Projection []string // nil = every column
	Filter     *string
	Sort       *model.SortSpec
	PageSize   int // already validated <= page.MaxPageSize at the dispatcher boundary
	Cursor     model.PageCursor
	// Conditions are ANDed after Filter. Values bind as parameters, never as SQL text.
	Conditions []model.Condition
	// StatementTimeout bounds the read on engines with a session mechanism; zero means none (
	// semantics).
	StatementTimeout time.Duration
}

// CountRequest is the Go analogue of adapter.ts's CountRequest.
type CountRequest struct {
	Path   model.NodePath
	Filter *string
	// Conditions are ANDed after Filter, bound as parameters.
	Conditions []model.Condition
	// StatementTimeout bounds the count on engines with a session mechanism; zero means none.
	StatementTimeout time.Duration
}

// CountResult is the Go analogue of adapter.ts's count() return shape.
type CountResult struct {
	Value int64
	Exact bool
}

// Truncated is a pointer, true only when the adapter hit its round budget with more to come; adapters that
// cannot truncate omit it.
type TreeChildren struct {
	Nodes     []model.TreeNode
	Truncated *bool
}

// Progress is the Go analogue of adapter.ts's Progress.
type Progress struct {
	Message string
	Done    *int
	Total   *int
}

// OpCtx is the op-scoped half of scheduler/ops.ts's RunOpCtx. Cancellation is not here — that is
// the context.Context every Adapter method already takes.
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
	// TxUnknown: the engine does not report it (MySQL has no in_transaction); the renderer reads
	// the statements instead.
	TxUnknown TxState = iota
	TxIdle
	TxOpen
)

// SetTransaction records the session's transaction state once a console batch has settled,
// success or failure.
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

// SetPath records the console path a batch ran against so the Operations panel re-run reopens there.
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
