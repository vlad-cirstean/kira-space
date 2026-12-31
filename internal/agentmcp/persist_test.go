package agentmcp

import (
	"bytes"
	"context"
	"encoding/json"
	"os"
	"sync"
	"testing"

	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/claude"
	"github.com/kirathecat/kira-studio/internal/tokenauth"
)

type memGrants struct {
	mu   sync.Mutex
	rows []tokenauth.Persisted
}

func (m *memGrants) Put(p tokenauth.Persisted) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	for i, r := range m.rows {
		if r.Session == p.Session && r.Kind == p.Kind && bytes.Equal(r.Hash, p.Hash) {
			m.rows[i] = p
			return nil
		}
	}
	m.rows = append(m.rows, p)
	return nil
}

func (m *memGrants) Delete(session, kind string, hash []byte) error {
	m.mu.Lock()
	defer m.mu.Unlock()
	for i, r := range m.rows {
		if r.Session == session && r.Kind == kind && bytes.Equal(r.Hash, hash) {
			m.rows = append(m.rows[:i], m.rows[i+1:]...)
			break
		}
	}
	return nil
}

func (m *memGrants) List(session, kind string) ([]tokenauth.Persisted, error) {
	m.mu.Lock()
	defer m.mu.Unlock()
	var out []tokenauth.Persisted
	for _, r := range m.rows {
		if r.Session == session && r.Kind == kind {
			out = append(out, r)
		}
	}
	return out, nil
}

func (m *memGrants) Prune([]string) error { return nil }

// A runner grant survives a new Server: the token the agent holds still verifies, the grant is
// the same.
func TestRunnerGrantRestore(t *testing.T) {
	store := &memGrants{}
	provider := func(id string) harness.Provider {
		if id == claude.New().ID() {
			return claude.New()
		}
		return nil
	}
	newServer := func() *Server {
		s := NewServer(Options{Dir: t.TempDir(), Store: store, Provider: provider})
		t.Cleanup(func() { _ = s.Close() })
		return s
	}
	first := newServer()
	cfg, _, err := first.Register(Grant{Agent: claude.New(), RunID: "run-1", SessionID: "sess-1", RunnerPort: 4242})
	if err != nil {
		t.Fatal(err)
	}
	if len(store.rows) != 1 || len(store.rows[0].Hash) == 0 {
		t.Fatalf("stored rows = %+v, want one with a hash", store.rows)
	}
	if got := runnerURLOf(t, cfg); got != "http://127.0.0.1:4242/mcp" {
		t.Fatalf("config url = %q, want the runner proxy", got)
	}
	token := tokenOf(t, cfg)
	_ = first.Close()

	second := newServer()
	grants, release, err := second.Restore("sess-1")
	if err != nil {
		t.Fatal(err)
	}
	if len(grants) != 1 || grants[0].RunID != "run-1" {
		t.Fatalf("restored = %+v", grants)
	}
	if info, err := second.verify(context.Background(), token, nil); err != nil || info == nil {
		t.Fatalf("restored token = %v, %v; want it to verify", info, err)
	}
	release()
	if len(store.rows) != 0 {
		t.Fatalf("rows after release = %+v, want none", store.rows)
	}
	if _, err := second.verify(context.Background(), token, nil); err == nil {
		t.Fatal("released token still verifies")
	}
}

// A grant stored without the field reads as confirmation off, the default.
func TestStoredGrantWithoutConfirm(t *testing.T) {
	s := NewServer(Options{Dir: t.TempDir(), Space: &fakeSpace{}, Orchestrator: fakeOrchestrator{}, Provider: func(string) harness.Provider { return claude.New() }})
	t.Cleanup(func() { _ = s.Close() })
	g, err := s.decodeGrant([]byte(`{"TaskID":"t","Space":true,"Role":"orchestrator","Spawn":true,"Agent":"claude"}`))
	if err != nil {
		t.Fatal(err)
	}
	if g.ConfirmCreate || s.toolSetOf(g).confirm {
		t.Fatalf("grant = %+v, want confirmation off", g)
	}
}

func cfgEntry(t *testing.T, path string) (url, token string) {
	t.Helper()
	raw, err := os.ReadFile(path)
	if err != nil {
		t.Fatal(err)
	}
	var cfg struct {
		MCPServers map[string]struct {
			URL     string            `json:"url"`
			Headers map[string]string `json:"headers"`
		} `json:"mcpServers"`
	}
	if err := json.Unmarshal(raw, &cfg); err != nil {
		t.Fatal(err)
	}
	e := cfg.MCPServers[ServerName]
	return e.URL, e.Headers["Authorization"][len("Bearer "):]
}

func runnerURLOf(t *testing.T, path string) string { u, _ := cfgEntry(t, path); return u }

func tokenOf(t *testing.T, path string) string { _, tok := cfgEntry(t, path); return tok }
