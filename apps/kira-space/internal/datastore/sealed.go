package datastore

import (
	"errors"
	"io/fs"
	"os"
	"path/filepath"

	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// Each asks whether one column holds a value only the storage key opens.
var sealedQueries = []string{
	`SELECT EXISTS(SELECT 1 FROM secret_values WHERE value != '')`,
	`SELECT EXISTS(SELECT 1 FROM connections WHERE mask_correlation_key != '')`,
	`SELECT EXISTS(SELECT 1 FROM api_variable_history WHERE secret_value != '')`,
	`SELECT EXISTS(SELECT 1 FROM environment_variable_history WHERE secret_value != '')`,
}

// HoldsSealed reports whether home's data.db holds a sealed value. It takes no lock and writes
// nothing. No file holds none; one that cannot be read counts as holding some.
func HoldsSealed(home string) bool {
	path := filepath.Join(home, File)
	if _, err := os.Stat(path); err != nil {
		return !errors.Is(err, fs.ErrNotExist)
	}
	db, err := sqlitex.OpenReadOnly(path)
	if err != nil {
		return true
	}
	defer func() { _ = db.Close() }()
	for _, query := range sealedQueries {
		var found bool
		if err := db.QueryRow(query).Scan(&found); err != nil || found {
			return true
		}
	}
	return false
}
