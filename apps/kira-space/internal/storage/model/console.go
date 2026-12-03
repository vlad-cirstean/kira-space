package model

import (
	"encoding/json"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
)

// ConsoleRequest is one execute() batch: path binds a connection and default database/schema;
// Statements is pre-split.
type ConsoleRequest struct {
	Path       NodePath
	Statements []string
	// Cap bounds each statement's result; zero fields mean the default; Go callers only.
	Cap page.ResultCap
	// ReadOnly forces the read-only wrap on a writable connection; set by the DB MCP read lane.
	ReadOnly bool
	// StatementTimeout is for Go callers only (dbmcp); zero means none; it applies to this request
	// only.
	StatementTimeout time.Duration
	// Params are bound values for placeholders; Go callers only (dbmcp); empty runs statements
	// unchanged.
	Params []BindParam
}

// BindParam is one value bound to a statement placeholder as a server-side parameter, never spliced
// into SQL.
type BindParam struct {
	// Label names the value in the op log and errors ("{{plain.ids}}"), never a value.
	Label string
	// Name is the placeholder name on ClickHouse ({name:Type}); empty for positional kinds.
	Name string
	// Value is compact JSON.
	Value json.RawMessage
}

// The renderer reads its own TS list; this is the Go-side copy for Mongo console callers.
var MongoConsoleMethods = []string{
	"find",
	"findOne",
	"insertOne",
	"insertMany",
	"updateOne",
	"updateMany",
	"deleteOne",
	"deleteMany",
	"countDocuments",
	"aggregate",
}
