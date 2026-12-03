package adapters

import "github.com/kirathecat/kira-studio/apps/kira-space/internal/page"

// PaginationStrategy mirrors shared/caps.ts's PaginationStrategy.
type PaginationStrategy string

const (
	PaginationKeyset       PaginationStrategy = "keyset"
	PaginationOffset       PaginationStrategy = "offset"
	PaginationCursor       PaginationStrategy = "cursor"
	PaginationToken        PaginationStrategy = "token"
	PaginationOffsetWindow PaginationStrategy = "offsetWindow"
	PaginationBatch        PaginationStrategy = "batch"
)

// Caps mirrors shared/caps.ts field order. MaxPageSize is a pointer with omitempty: 0 would fail
// capsSchema.parse (positive-int) in TypeScript.
type Caps struct {
	Tabular         bool          `json:"tabular"`
	Documents       bool          `json:"documents"`
	KeyValue        bool          `json:"keyValue"`
	Stream          bool          `json:"stream"`
	KeyBrowser      bool          `json:"keyBrowser"`
	KeyTypes        bool          `json:"keyTypes"`
	DefaultPageKind page.PageKind `json:"defaultPageKind"`
	SQL             bool          `json:"sql"`
	Definition      bool          `json:"definition"`
	Describe        bool          `json:"describe"`
	// SchemaColumns is true for the five SQL kinds (postgres, mariadb, mysql, sqlite, clickhouse); false
	// for mongo and non-SQL kinds.
	SchemaColumns bool               `json:"schemaColumns"`
	Projection    bool               `json:"projection"`
	ServerFilter  bool               `json:"serverFilter"`
	ExactCount    bool               `json:"exactCount"`
	Pagination    PaginationStrategy `json:"pagination"`
	ForeignKeys   bool               `json:"foreignKeys"`
	CanInsert     bool               `json:"canInsert"`
	CanUpdate     bool               `json:"canUpdate"`
	CanDelete     bool               `json:"canDelete"`
	Writable      bool               `json:"writable"`
	Transactions  bool               `json:"transactions"`
	Cancel        bool               `json:"cancel"`
	FileTransfer  bool               `json:"fileTransfer"`
	MaxPageSize   *int               `json:"maxPageSize,omitempty"`
}

// RelationalCaps is the shared caps value of the four relational engines; each package still declares its own.
var RelationalCaps = Caps{
	Tabular: true, Documents: false, KeyValue: false, Stream: false,
	KeyBrowser: false, KeyTypes: false, DefaultPageKind: page.PageKindTabular,
	SQL: true, Definition: true, Describe: true, SchemaColumns: true,
	Projection: true, ServerFilter: true, ExactCount: true, Pagination: PaginationKeyset,
	ForeignKeys: true, CanInsert: true, CanUpdate: true, CanDelete: true,
	Writable: true, Transactions: true, Cancel: true, FileTransfer: false,
}
