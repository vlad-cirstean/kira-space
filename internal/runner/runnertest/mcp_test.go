package runnertest

import (
	"context"
	"fmt"
	"io"
	"net/http"
	"net/http/httptest"
	"strings"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/pack"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

func getMCP(t *testing.T, port int, token string) (int, string) {
	t.Helper()
	req, err := http.NewRequest(http.MethodPost, fmt.Sprintf("http://127.0.0.1:%d/mcp", port), strings.NewReader("{}"))
	if err != nil {
		t.Fatal(err)
	}
	req.Header.Set("Authorization", "Bearer "+token)
	resp, err := http.DefaultClient.Do(req)
	if err != nil {
		t.Fatal(err)
	}
	defer resp.Body.Close()
	b, _ := io.ReadAll(resp.Body)
	return resp.StatusCode, string(b)
}

// The proxy answers 503 while no desktop is linked, forwards to the desktop's own listener while
// one is, and keeps its ports across a daemon restart.
func TestMCPProxy(t *testing.T) {
	Leaks(t)
	state := t.TempDir()
	srv := InProcess(t, state, nil)

	agentUp := httptest.NewServer(http.HandlerFunc(func(w http.ResponseWriter, r *http.Request) {
		_, _ = fmt.Fprintf(w, "agent %s", r.Header.Get("Authorization"))
	}))
	t.Cleanup(agentUp.Close)
	// The db listener is not running: its dials get an Error.
	addrs := map[string]string{proto.MCPAgent: strings.TrimPrefix(agentUp.URL, "http://")}
	handle := func(ctx context.Context, first proto.Message, st pack.HalfCloser) {
		if d, ok := first.(*proto.MCPDial); ok {
			_ = client.ServeMCP(ctx, st, addrs[d.Which])
		}
	}

	setup := NewClient(t, Unix(state), &MemStore{}, nil)
	env, err := setup.MCPEnv(context.Background())
	if err != nil {
		t.Fatal(err)
	}
	if env.Agent == 0 || env.DB == 0 || env.Script == 0 || env.Agent == env.DB || env.Script == env.DB || env.Script == env.Agent {
		t.Fatalf("ports = %+v", env)
	}
	if code, body := getMCP(t, env.Agent, "t"); code != http.StatusServiceUnavailable || body != daemon.OfflineBody {
		t.Fatalf("offline = %d %q, want 503 %q", code, body, daemon.OfflineBody)
	}

	desk := NewClient(t, Unix(state), &MemStore{}, func(c *client.Config) { c.Options.OnPeerStream = handle })
	if _, err := desk.MCPEnv(context.Background()); err != nil {
		t.Fatal(err)
	}
	WaitFor(t, 5*time.Second, "desktop link", func() bool {
		code, body := getMCP(t, env.Agent, "tok")
		return code == http.StatusOK && body == "agent Bearer tok"
	})
	if code, _ := getMCP(t, env.DB, "tok"); code != http.StatusServiceUnavailable {
		t.Fatalf("db with no desktop listener = %d, want 503", code)
	}

	// A new daemon on the same state binds the same ports.
	_ = srv.Close()
	InProcess(t, state, nil)
	c2 := NewClient(t, Unix(state), &MemStore{}, nil)
	env2, err := c2.MCPEnv(context.Background())
	if err != nil {
		t.Fatal(err)
	}
	if env2.Agent != env.Agent || env2.DB != env.DB {
		t.Fatalf("ports after restart = %+v, want %+v", env2, env)
	}
}
