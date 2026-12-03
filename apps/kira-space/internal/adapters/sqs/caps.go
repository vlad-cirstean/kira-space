package sqs

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
)

// caps is stream-shaped with batch pagination (poll on demand, no addressable position), approximate count only and no console.
var caps = adapters.Caps{
	Tabular:         false,
	Documents:       false,
	KeyValue:        false,
	Stream:          true,
	KeyBrowser:      false,
	KeyTypes:        false,
	DefaultPageKind: page.PageKindStream,
	SQL:             false,
	// A queue's attributes (visibility timeout, retention, redrive policy, FIFO/dedup, KMS key, ARN) from one GetQueueAttributes call, with no message read.
	Definition: true,
	// Describe throws E_UNSUPPORTED (adapter.go) — a queue has no column/PK/FK metadata.
	Describe:      false,
	SchemaColumns: false,
	Projection:    false,
	ServerFilter:  false,
	ExactCount:    false, // ApproximateNumberOfMessages only
	Pagination:    adapters.PaginationBatch,
	ForeignKeys:   false,
	// SendMessage/DeleteMessage give CanInsert and CanDelete; no CanUpdate, since a delivered message is only replaced by delete+resend.
	CanInsert:    true,
	CanUpdate:    false,
	CanDelete:    true,
	Writable:     true,
	Transactions: false,
	Cancel:       true, // the op's own ctx aborting the in-flight SDK call is fully effective
	FileTransfer: false,
}
