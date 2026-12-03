package repos

import (
	"database/sql"
	"fmt"
	"log/slog"
)

// reclaimThresholdBytes triggers incremental_vacuum at startup; below it the page moves are churn with no user-visible benefit.
const reclaimThresholdBytes = 16 * 1024 * 1024

// Maintenance is housekeeping on the whole database file rather than one table, so it is separate from Repos.
type Maintenance struct {
	DB *sql.DB
}

// Run once at startup beside the two SweepOrphans calls: quit is when a write must not go wrong, like every other sweep here.
func (m *Maintenance) Reclaim() error {
	var autoVacuum int
	if err := m.DB.QueryRow(`PRAGMA auto_vacuum`).Scan(&autoVacuum); err != nil {
		return fmt.Errorf("repos/maintenance: read auto_vacuum: %w", err)
	}
	if autoVacuum != 2 { // 2 = INCREMENTAL; a database opened before this phase reads 0 (NONE).
		return nil
	}

	var freelistPages, pageSize int64
	if err := m.DB.QueryRow(`PRAGMA freelist_count`).Scan(&freelistPages); err != nil {
		return fmt.Errorf("repos/maintenance: read freelist_count: %w", err)
	}
	if err := m.DB.QueryRow(`PRAGMA page_size`).Scan(&pageSize); err != nil {
		return fmt.Errorf("repos/maintenance: read page_size: %w", err)
	}

	freelistBytes := freelistPages * pageSize
	if freelistBytes <= reclaimThresholdBytes {
		return nil
	}

	if _, err := m.DB.Exec(`PRAGMA incremental_vacuum`); err != nil {
		return fmt.Errorf("repos/maintenance: incremental_vacuum: %w", err)
	}
	slog.Info("reclaimed freed pages", "scope", "storage/maintenance", "freedBytes", freelistBytes)
	return nil
}
