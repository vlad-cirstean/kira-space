package kafka

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
)

// caps is the Kafka capability set.
var caps = adapters.Caps{
	Tabular:         false,
	Documents:       false,
	KeyValue:        false,
	Stream:          true,
	KeyBrowser:      false,
	KeyTypes:        false,
	DefaultPageKind: page.PageKindStream,
	SQL:             false,
	Definition:      true,
	// Describe throws E_UNSUPPORTED (adapter.go): a stream has no column/PK/FK metadata; never
	// issued by the definition view.
	Describe:      false,
	SchemaColumns: false,
	Projection:    false,
	ServerFilter:  false,
	ExactCount:    false, // high - low over-counts compacted and transactional topics
	Pagination:    adapters.PaginationOffsetWindow,
	ForeignKeys:   false,
	// canInsert comes from ProduceSync; canUpdate and canDelete stay false: Kafka has no
	// per-message update or delete.
	CanInsert:    true,
	CanUpdate:    false,
	CanDelete:    false,
	Writable:     true,
	Transactions: false,
	// A ctx abort of an in-flight PollRecords/kadm call is effective though Cancel() returns false
	// (see adapter.go).
	Cancel:       true,
	FileTransfer: false,
}
