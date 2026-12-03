package adapterhost

import (
	"fmt"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Wire shapes for the data plane, each with a Validate(): json.Unmarshal does no schema validation, so each constrained field gets an explicit check.

const maxFilterChars = 4096

func validFilter(f *string) error {
	if f != nil && model.UTF16Len(*f) > maxFilterChars {
		return fmt.Errorf("filter exceeds %d UTF-16 units", maxFilterChars)
	}
	return nil
}

func validPageSize(n int) error {
	switch n {
	case 10, 100, 1000, 10000:
		return nil
	default:
		return fmt.Errorf("invalid pageSize: %d", n)
	}
}

func validCursor(c model.PageCursor) error {
	switch c.Mode {
	case "offset":
		if c.Offset < 0 {
			return fmt.Errorf("cursor offset must be >= 0")
		}
		return nil
	case "after", "before":
		return nil
	default:
		return fmt.Errorf("invalid cursor mode: %q", c.Mode)
	}
}

// ReadRequestWire is the read request's wire shape.
type ReadRequestWire struct {
	OpID         string           `json:"opId"`
	TabID        *string          `json:"tabId"`
	ConnectionID string           `json:"connectionId"`
	Path         string           `json:"path"`
	Projection   []string         `json:"projection"`
	Filter       *string          `json:"filter"`
	Sort         *model.SortSpec  `json:"sort"`
	PageSize     int              `json:"pageSize"`
	Cursor       model.PageCursor `json:"cursor"`
}

func (r ReadRequestWire) Validate() error {
	if r.ConnectionID == "" {
		return fmt.Errorf("connectionId is required")
	}
	if err := validFilter(r.Filter); err != nil {
		return err
	}
	if err := validPageSize(r.PageSize); err != nil {
		return err
	}
	return validCursor(r.Cursor)
}

// ReadResponse is the read response's wire shape.
type ReadResponse struct {
	Page   page.Page `json:"page"`
	Source string    `json:"source"` // "cache" | "server"
}

// CountRequestWire is the count request's wire shape.
type CountRequestWire struct {
	OpID         string  `json:"opId"`
	TabID        *string `json:"tabId"`
	ConnectionID string  `json:"connectionId"`
	Path         string  `json:"path"`
	Filter       *string `json:"filter"`
	Refresh      bool    `json:"refresh"`
}

func (r CountRequestWire) Validate() error {
	if r.ConnectionID == "" {
		return fmt.Errorf("connectionId is required")
	}
	return validFilter(r.Filter)
}

// CountResponse is the count response's wire shape.
type CountResponse struct {
	Value  int64  `json:"value"`
	Exact  bool   `json:"exact"`
	At     int64  `json:"at"`
	Stale  bool   `json:"stale"`
	Source string `json:"source"` // "cache" | "server"
}

// InvalidateRequestWire is the invalidate request's wire shape. Scope defaults to "all" (the
// explicit Refresh button) when empty, matching the TS optional field's own default.
type InvalidateRequestWire struct {
	ConnectionID string `json:"connectionId"`
	Path         string `json:"path"`
	Scope        string `json:"scope"` // "" | "all" | "pages"
}

func (r InvalidateRequestWire) Validate() error {
	if r.ConnectionID == "" {
		return fmt.Errorf("connectionId is required")
	}
	switch r.Scope {
	case "", "all", "pages":
		return nil
	default:
		return fmt.Errorf("invalid scope: %q", r.Scope)
	}
}

// PreviewRequestWire is the preview request's wire shape.
type PreviewRequestWire struct {
	ConnectionID string                `json:"connectionId"`
	Path         string                `json:"path"`
	Ops          []model.MutationRowOp `json:"ops"`
}

func (r PreviewRequestWire) Validate() error {
	if r.ConnectionID == "" {
		return fmt.Errorf("connectionId is required")
	}
	return nil
}

// PreviewResponse is the preview response's wire shape.
type PreviewResponse struct {
	Statements []string `json:"statements"`
}

// MutateRequestWire is the mutate request's wire shape.
type MutateRequestWire struct {
	OpID         string                `json:"opId"`
	TabID        *string               `json:"tabId"`
	ConnectionID string                `json:"connectionId"`
	Path         string                `json:"path"`
	Ops          []model.MutationRowOp `json:"ops"`
}

func (r MutateRequestWire) Validate() error {
	if r.ConnectionID == "" {
		return fmt.Errorf("connectionId is required")
	}
	return nil
}

// MutateResponse is the mutate response's wire shape.
type MutateResponse struct {
	AffectedRows int `json:"affectedRows"`
}

// ExecuteRequestWire is the execute request's wire shape.
type ExecuteRequestWire struct {
	OpID         string   `json:"opId"`
	TabID        *string  `json:"tabId"`
	ConnectionID string   `json:"connectionId"`
	Path         string   `json:"path"`
	Statements   []string `json:"statements"`
	// Cap is set by Go callers only (dbmcp); zero means adapters.DefaultConsoleCap.
	Cap page.ResultCap `json:"-"`
	// ReadOnly is set by Go callers only (dbmcp); see model.ConsoleRequest.ReadOnly.
	ReadOnly bool `json:"-"`
	// StatementTimeout is set by Go callers only (dbmcp); zero means none. See model.ConsoleRequest.
	StatementTimeout time.Duration `json:"-"`
	// TimeoutByEngine is set with StatementTimeout when the engine enforces it too: the host timer
	// then fires after a grace period instead of at the limit.
	TimeoutByEngine bool `json:"-"`
	// Params are set by Go callers only (dbmcp); see model.ConsoleRequest.Params.
	Params []model.BindParam `json:"-"`
}

func (r ExecuteRequestWire) Validate() error {
	if r.OpID == "" {
		return fmt.Errorf("opId is required")
	}
	if r.ConnectionID == "" {
		return fmt.Errorf("connectionId is required")
	}
	if len(r.Statements) == 0 {
		return fmt.Errorf("statements must be non-empty")
	}
	return nil
}

// ExecuteResponse is the execute response's wire shape.
type ExecuteResponse struct {
	Pages []page.Page `json:"pages"`
	// Transaction is the session's transaction state after the batch, for engines that report it.
	Transaction adapters.TxState `json:"transaction"`
}

const maxLocalFilePathChars = 4096

// ObjectDownloadRequestWire is the object download request's wire shape.
type ObjectDownloadRequestWire struct {
	OpID         string  `json:"opId"`
	TabID        *string `json:"tabId"`
	ConnectionID string  `json:"connectionId"`
	Path         string  `json:"path"`
	DestPath     string  `json:"destPath"`
}

func (r ObjectDownloadRequestWire) Validate() error {
	if r.ConnectionID == "" {
		return fmt.Errorf("connectionId is required")
	}
	if r.DestPath == "" || len([]rune(r.DestPath)) > maxLocalFilePathChars {
		return fmt.Errorf("destPath must be 1-%d characters", maxLocalFilePathChars)
	}
	return nil
}

// ObjectDownloadResponse is the object download response's wire shape.
type ObjectDownloadResponse struct {
	Bytes int64 `json:"bytes"`
}
