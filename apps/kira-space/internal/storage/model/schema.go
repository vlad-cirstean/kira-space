package model

// ConnectionDDL mirrors packages/shared/domain/schema.ts's connectionDdlSchema — the DDL text a
// user pastes for one connection so the SQL language service can complete/diagnose/hover against
// it.
type ConnectionDDL struct {
	ConnectionID string `json:"connectionId"`
	DDL          string `json:"ddl"`
	UpdatedAt    string `json:"updatedAt"`
}
