package repos

import "database/sql"

// BlockRepos are the repos of the Go block's own data, built apart from New: it reads nothing of
// settings, layout or tabs.
type BlockRepos struct {
	Connections     *ConnectionsRepo
	Metadata        *MetadataCacheRepo
	MaskRules       *MaskRulesRepo
	MaskKeys        *MaskKeysRepo
	MaskReview      *MaskReviewRepo
	SavedQueries    *SavedQueriesRepo
	FilterHistory   *FilterHistoryRepo
	Collections     *CollectionsRepo
	Environments    *EnvironmentsRepo
	Variables       *VariablesRepo
	ResponseHistory *ResponseHistoryRepo
	GrpcHistory     *GrpcHistoryRepo
	DbAudit         *DbAuditRepo
	// RunnerGrants holds the database grants of runner agents.
	RunnerGrants *RunnerGrantsRepo
}

// NewBlockRepos builds the repos over db; cipher seals variables and mask keys.
func NewBlockRepos(db *sql.DB, cipher Cipher) *BlockRepos {
	return &BlockRepos{
		Connections:     &ConnectionsRepo{DB: db},
		Metadata:        &MetadataCacheRepo{DB: db},
		MaskRules:       &MaskRulesRepo{DB: db},
		MaskKeys:        NewMaskKeys(db, cipher),
		MaskReview:      &MaskReviewRepo{DB: db},
		SavedQueries:    &SavedQueriesRepo{DB: db},
		FilterHistory:   &FilterHistoryRepo{DB: db},
		Collections:     &CollectionsRepo{DB: db},
		Environments:    NewEnvironments(db, cipher),
		Variables:       NewVariables(db, cipher),
		ResponseHistory: &ResponseHistoryRepo{DB: db},
		GrpcHistory:     &GrpcHistoryRepo{DB: db},
		DbAudit:         &DbAuditRepo{DB: db},
		RunnerGrants:    &RunnerGrantsRepo{DB: db},
	}
}
