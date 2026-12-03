package model

// GitHostSchemaVersion is the persisted index layout; a lower stored value drops the repo's rows
// and resyncs.
const GitHostSchemaVersion = 3

// GitHostChangeRequest is one cached change request: State open|closed|merged, draft is open plus
// Draft, times Unix ms.
type GitHostChangeRequest struct {
	Number         int
	NodeID         string
	HeadRef        string
	HeadOwner      string
	HeadSha        string
	BaseRef        string
	State          string
	Draft          bool
	Title          string
	URL            string
	ReviewDecision string
	ChecksState    string
	// Mergeable is "mergeable" | "conflicting" | ""; AutoMerge marks auto-merge on.
	Mergeable string
	AutoMerge bool
	// CommentCount and Assignees are nil when the host does not say.
	CommentCount *int
	Assignees    []string
	UpdatedAt    int64
	SyncedAt     int64
}

// GitHostSyncState is one repository's sync position; times are Unix milliseconds.
type GitHostSyncState struct {
	// Account is the host account the rows were read as.
	Account string
	// WatermarkUpdatedAt is the newest updatedAt fully ingested.
	WatermarkUpdatedAt int64
	ETag               string
	LastFullSyncAt     int64
	LastDeltaAt        int64
	LastChecksAt       int64
	// BackfillCursor resumes an interrupted full load.
	BackfillCursor   string
	BackfillComplete bool
	// DeltaFloor is the watermark before a delta that overflowed the page cap; the resumed walk
	// ends there. 0 for a first backfill.
	DeltaFloor    int64
	SchemaVersion int
}
