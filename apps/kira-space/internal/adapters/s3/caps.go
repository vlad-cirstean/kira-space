package s3

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
)

// caps reuses the keyvalue shape: one object's metadata and body is a flat field/value listing, like a redis hash.
var caps = adapters.Caps{
	Tabular:    false,
	Documents:  false,
	KeyValue:   true,
	Stream:     false,
	KeyBrowser: true, // a bucket's prefix/object space is unbounded — browsed in a Browse tab
	// Every S3 object is "a file" with no per-item type; the type-badge work is scoped to Redis.
	KeyTypes:        false,
	DefaultPageKind: page.PageKindKeyValue,
	SQL:             false,
	// Stays false as a named follow-up: an object shows full metadata in its keyvalue view, and a bucket's
	// properties take five SDK calls a single-bucket IAM policy routinely denies.
	Definition: false,
	// Describe throws E_UNSUPPORTED (adapter.go). Definition is already false above, so this is a
	// coincidence of two unrelated flags, not something Describe:false relies on.
	Describe:      false,
	SchemaColumns: false,
	Projection:    false,
	ServerFilter:  false,
	// countObject (read.go) counts one object's fields via HeadObject, always exact, as redis/caps.go does
	// per key.
	ExactCount:  true,
	Pagination:  adapters.PaginationToken, // ListObjectsV2's own ContinuationToken
	ForeignKeys: false,
	// An object's body is replaced via PutObject (CanUpdate), created by local-file upload (CanInsert) and removed by DeleteObject (CanDelete).
	CanInsert:    true,
	CanUpdate:    true,
	CanDelete:    true,
	Writable:     true,
	Transactions: false,
	Cancel:       true, // the op's own ctx aborting the in-flight SDK call is fully effective
	// Gates Download outright and Upload with CanInsert: the only engine whose items are files moved through an OS dialog.
	FileTransfer: true,
}
