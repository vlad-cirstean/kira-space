package storage_test

import "github.com/kirathecat/kira-studio/internal/sqlitex"

// migrationsBefore keeps the schema at the state just before a migration, whatever lands after it.
func migrationsBefore(all []sqlitex.Migration, version int) []sqlitex.Migration {
	for i, m := range all {
		if m.Version >= version {
			return all[:i]
		}
	}
	return all
}
