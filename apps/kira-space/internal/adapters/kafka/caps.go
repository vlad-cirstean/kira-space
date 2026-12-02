package kafka

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
)

// caps is caps.ts's kafkaCaps, field for field ( E17).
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
	// produce.go's ProduceSync lands canInsert here. A topic's log is immutable, so Kafka never
	// gets canUpdate or canDelete — there is no per-message update or delete in the Kafka API,
	// only retention/compaction at the topic level — these two stay false permanently, not "not
	// yet implemented".
	CanInsert:    true,
	CanUpdate:    false,
	CanDelete:    false,
	Writable:     true,
	Transactions: false,
	// The op's own ctx aborting an in-flight PollRecords/kadm call is fully effective ( E3),
	// confirmed promptly by KF-2 — honest despite Cancel() itself always returning false (see
	// adapter.go's comment for why the mechanism and the RPC are different things).
	Cancel:       true,
	FileTransfer: false,
}
