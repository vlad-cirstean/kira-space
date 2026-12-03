package clickhouse

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
)

// CanUpdate/CanDelete false (MergeTree PRIMARY KEY is a sparse index, not unique); offset pagination; no
// foreign keys; Cancel true via KILL QUERY on a free pooled connection.
var caps = adapters.Caps{
	Tabular:         true,
	Documents:       false,
	KeyValue:        false,
	Stream:          false,
	KeyBrowser:      false,
	KeyTypes:        false,
	DefaultPageKind: page.PageKindTabular,
	SQL:             true,
	Definition:      true,
	Describe:        true,
	SchemaColumns:   true,
	Projection:      true,
	ServerFilter:    true,
	ExactCount:      true,
	Pagination:      adapters.PaginationOffset,
	ForeignKeys:     false,
	CanInsert:       true,
	CanUpdate:       false,
	CanDelete:       false,
	Writable:        true,
	Transactions:    false,
	Cancel:          true,
	FileTransfer:    false,
}
