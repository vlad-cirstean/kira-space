package kafka

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
)

// caps is caps.ts's kafkaCaps, field for field.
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
	// Describe throws E_UNSUPPORTED (adapter.go) — a stream has no column/PK/FK metadata. Gates
	// the definition view's separate describe() load so it's never issued.
	Describe:      false,
	SchemaColumns: false,
	Projection:    false,
	ServerFilter:  false,
	ExactCount:    false, // high - low summed across partitions over-counts compacted and transactional topics
	Pagination:    adapters.PaginationOffsetWindow,
	ForeignKeys:   false,
	// canInsert comes from ProduceSync. canUpdate and canDelete stay false permanently: the Kafka API has
	// no per-message update or delete, only topic-level retention and compaction.
	CanInsert:    true,
	CanUpdate:    false,
	CanDelete:    false,
	Writable:     true,
	Transactions: false,
	// A ctx abort of an in-flight PollRecords/kadm call is effective even though Cancel() returns false
	// (see adapter.go).
	Cancel:       true,
	FileTransfer: false,
}
