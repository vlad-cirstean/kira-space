package adeflow_test

import (
	"errors"
	"io/fs"
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
)

// dialSession connects to the database tools like an agent's own client, which gives up on a call.
func dialSession(t *testing.T, app *wireapp.App, g testseam.Grant) *mcp.ClientSession {
	t.Helper()
	sess, err := app.DbToolsWithin(g, 30*time.Second)
	if err != nil {
		t.Fatalf("connect %s: %v", g.URL, err)
	}
	return sess
}

// dbHelperToken reads the token the external server's headers helper hands out; ok is false
// without one.
func dbHelperToken(spaceHome string) (string, bool, error) {
	data, err := os.ReadFile(filepath.Join(spaceHome, "mcp-db-header.token"))
	if errors.Is(err, fs.ErrNotExist) {
		return "", false, nil
	}
	return string(data), err == nil, err
}
