package adeflow_test

import (
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"time"
)

// dbCallLimit is how long these database sessions wait on a call, as an agent's own client does.
const dbCallLimit = 30 * time.Second

// dbHelperToken reads the token the external server's headers helper hands out; ok is false
// without one.
func dbHelperToken(spaceHome string) (string, bool, error) {
	data, err := os.ReadFile(filepath.Join(spaceHome, "mcp-db-header.token"))
	if errors.Is(err, fs.ErrNotExist) {
		return "", false, nil
	}
	return string(data), err == nil, err
}
