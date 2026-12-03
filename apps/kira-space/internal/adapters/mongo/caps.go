package mongo

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
)

// caps is document-shaped, with cursor pagination, estimate-only count, no FK navigation and a shell-style console.
var caps = adapters.Caps{
	Tabular:         false,
	Documents:       true,
	KeyValue:        false,
	Stream:          false,
	KeyBrowser:      false,
	KeyTypes:        false,
	DefaultPageKind: page.PageKindDocument,
	SQL:             true,
	Definition:      true,
	Describe:        true,
	SchemaColumns:   false,
	Projection:      true,
	ServerFilter:    true,
	ExactCount:      false,
	Pagination:      adapters.PaginationCursor,
	ForeignKeys:     false,
	CanInsert:       true,
	CanUpdate:       true,
	CanDelete:       true,
	Writable:        true,
	Transactions:    false,
	Cancel:          true,
	FileTransfer:    false,
}
