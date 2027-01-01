package adeflow_test

import (
	"errors"
	"io/fs"
	"net/http"
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/modelcontextprotocol/go-sdk/mcp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
)

type dialBearer string

func (b dialBearer) RoundTrip(r *http.Request) (*http.Response, error) {
	r = r.Clone(r.Context())
	r.Header.Set("Authorization", "Bearer "+string(b))
	return http.DefaultTransport.RoundTrip(r)
}

// dialSession connects to the database tools like an agent's own client, which gives up on a call.
func dialSession(t *testing.T, g testseam.Grant) *mcp.ClientSession {
	t.Helper()
	client := mcp.NewClient(&mcp.Implementation{Name: "flow-session", Version: "1"}, nil)
	sess, err := client.Connect(ctx, &mcp.StreamableClientTransport{
		Endpoint: g.URL, HTTPClient: &http.Client{Transport: dialBearer(g.Token), Timeout: 30 * time.Second},
	}, nil)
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
