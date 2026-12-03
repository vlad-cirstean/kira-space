package redis

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
)

// caps: Cancel is true though Cancel() returns false: CheckCancelled between bounded SCAN rounds is
// fully effective.
var caps = adapters.Caps{
	Tabular:    false,
	Documents:  false,
	KeyValue:   true,
	Stream:     false,
	KeyBrowser: true, // unbounded key namespace: browse in a tab
	// KeyTypes pipelines TYPE per path, windowed to visible rows, not the whole (up to 200 000-key)
	// level.
	KeyTypes:        true,
	DefaultPageKind: page.PageKindKeyValue,
	SQL:             true,
	// stays false permanently — a key's type/TTL/memory usage are already on every
	// KeyValuePage.
	Definition:    false,
	Describe:      false,
	SchemaColumns: false,
	Projection:    false,
	ServerFilter:  false,
	// Per-key counts use O(1) exact type-length commands (HLEN/SCARD/ZCARD/LLEN/XLEN, or 1 for a
	// string).
	ExactCount:  true,
	Pagination:  adapters.PaginationCursor,
	ForeignKeys: false,
	// mutate.go backs all three: insert (SET ... NX, strings only), update (plain SET, strings
	// only), delete (DEL, any type).
	CanInsert:    true,
	CanUpdate:    true,
	CanDelete:    true,
	Writable:     true,
	Transactions: false,
	Cancel:       true,
	FileTransfer: false,
}
