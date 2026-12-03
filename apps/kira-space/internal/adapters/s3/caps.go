package s3

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
)

// caps reuses the keyvalue shape: an object is a flat field/value listing, like a redis hash.
var caps = adapters.Caps{
	Tabular:    false,
	Documents:  false,
	KeyValue:   true,
	Stream:     false,
	KeyBrowser: true, // unbounded prefix/object space: browse in a tab
	// S3 objects are files with no per-item type; type badges are Redis-only.
	KeyTypes:        false,
	DefaultPageKind: page.PageKindKeyValue,
	SQL:             false,
	// Stays false: objects show full metadata in keyvalue, and bucket properties need five SDK
	// calls single-bucket IAM policies often deny.
	Definition: false,
	// Describe throws E_UNSUPPORTED (adapter.go); that does not rely on Definition being false.
	Describe:      false,
	SchemaColumns: false,
	Projection:    false,
	ServerFilter:  false,
	// countObject (read.go) counts one object's fields via HeadObject, always exact.
	ExactCount:  true,
	Pagination:  adapters.PaginationToken, // ListObjectsV2's own ContinuationToken
	ForeignKeys: false,
	// Bodies replace via PutObject (CanUpdate), create by upload (CanInsert), remove via
	// DeleteObject (CanDelete).
	CanInsert:    true,
	CanUpdate:    true,
	CanDelete:    true,
	Writable:     true,
	Transactions: false,
	Cancel:       true, // op ctx aborts the SDK call fully
	// Gates Download, and Upload with CanInsert: the only engine whose items are files.
	FileTransfer: true,
}
