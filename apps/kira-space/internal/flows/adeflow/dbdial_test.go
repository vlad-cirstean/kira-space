package adeflow

import (
	"net/http"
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
