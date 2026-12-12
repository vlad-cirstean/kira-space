package agentmcp

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"slices"

	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/mcphttp"
	"github.com/kirathecat/kira-studio/internal/tokenauth"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// grantDoc is a grant as stored: everything but the provider (kept by id) and Extra (its servers
// hold their own tokens and are only written into the config at registration).
type grantDoc struct {
	RunID     string
	TaskID    string
	SessionID string
	Space     bool
	Git       *GitGrant
	Results   []ResultSpec
	Review    *ReviewGrant
	Sandbox   *SandboxGrant
	// Orchestrator is the previous shape of Spawn; read only.
	Orchestrator bool `json:",omitempty"`
	Role         string
	Spawn        bool
	StepID       string
	Agent        string
	OneShot      bool
	RunnerPort   int
	Finished     bool
}

// persistKey is the id a persisted grant lives under: its Kira session, else its run.
func persistKey(g Grant) string {
	if g.SessionID != "" {
		return g.SessionID
	}
	return g.RunID
}

// runnerURL is the MCP endpoint of the runner's proxy on port.
func runnerURL(port int) string { return fmt.Sprintf("http://127.0.0.1:%d%s", port, mcphttp.Path) }

// addLocked appends a registration and returns its id; s.mu is held.
func (s *Server) addLocked(r registration) uint64 {
	s.seq++
	r.id = s.seq
	r.ctx, r.cancel = context.WithCancel(context.Background())
	s.tokens = append(s.tokens, r)
	return r.id
}

func (s *Server) persist(g Grant, hash, salt []byte, finished bool) error {
	agent := ""
	if g.Agent != nil {
		agent = g.Agent.ID()
	}
	doc, err := json.Marshal(grantDoc{
		RunID: g.RunID, TaskID: g.TaskID, SessionID: g.SessionID, Space: g.Space, Git: g.Git, Results: g.Results,
		Review: g.Review, Sandbox: g.Sandbox, Role: g.Role, Spawn: g.Spawn, StepID: g.StepID, Agent: agent,
		OneShot: g.OneShot, RunnerPort: g.RunnerPort, Finished: finished,
	})
	if err != nil {
		return err
	}
	return s.store.Put(tokenauth.Persisted{Session: persistKey(g), Kind: tokenauth.KindAgent, Hash: hash, Salt: salt, Grant: doc})
}

// persistFinished stores the finished flag of registration id, unless a release already dropped it.
func (s *Server) persistFinished(id uint64, g Grant, hash, salt []byte) {
	s.rowMu.Lock()
	defer s.rowMu.Unlock()
	s.mu.Lock()
	live := slices.ContainsFunc(s.tokens, func(r registration) bool { return r.id == id })
	s.mu.Unlock()
	if live {
		_ = s.persist(g, hash, salt, true)
	}
}

// unpersist drops a released grant's row. A failure is logged by the store's caller chain at worst:
// the row is pruned at the next start.
func (s *Server) unpersist(g Grant, hash []byte) {
	if g.RunnerPort > 0 && s.store != nil {
		s.rowMu.Lock()
		defer s.rowMu.Unlock()
		_ = s.store.Delete(persistKey(g), tokenauth.KindAgent, hash)
	}
}

// Restore registers the stored grants of session again, with the hashes and salts they were
// minted with, so the tokens an agent holds keep working. It returns the grants and one release
// that drops them and their rows. A session with no grant returns none.
func (s *Server) Restore(session string) ([]Grant, func(), error) {
	if s.store == nil {
		return nil, func() {}, nil
	}
	rows, err := s.store.List(session, tokenauth.KindAgent)
	if err != nil {
		return nil, nil, err
	}
	s.mu.Lock()
	if err := s.startLocked(); err != nil {
		s.mu.Unlock()
		return nil, nil, err
	}
	s.mu.Unlock()
	var (
		grants []Grant
		ids    []uint64
		hashes [][]byte
	)
	for _, row := range rows {
		g, finished, err := s.decodeGrant(row.Grant)
		if err != nil {
			s.dropRestored(ids)
			return nil, nil, fmt.Errorf("agentmcp: restore grant of %s: %w", session, err)
		}
		perRun := s.perRunServer(g)
		s.mu.Lock()
		id := s.addLocked(registration{grant: g, hash: row.Hash, salt: row.Salt, server: perRun, finished: finished})
		s.mu.Unlock()
		grants, ids, hashes = append(grants, g), append(ids, id), append(hashes, row.Hash)
	}
	release := func() {
		s.dropRestored(ids)
		s.rowMu.Lock()
		defer s.rowMu.Unlock()
		for _, h := range hashes {
			_ = s.store.Delete(session, tokenauth.KindAgent, h)
		}
	}
	return grants, release, nil
}

func (s *Server) dropRestored(ids []uint64) {
	for _, id := range ids {
		s.forget(id)
	}
}

func (s *Server) decodeGrant(raw []byte) (Grant, bool, error) {
	var d grantDoc
	if err := json.Unmarshal(raw, &d); err != nil {
		return Grant{}, false, err
	}
	var agent harness.Provider
	if s.provider != nil {
		agent = s.provider(d.Agent)
	}
	if agent == nil {
		return Grant{}, false, errors.New("provider " + d.Agent + " is gone")
	}
	g := Grant{
		RunID: d.RunID, TaskID: d.TaskID, SessionID: d.SessionID, Space: d.Space, Git: d.Git, Results: d.Results,
		Review: d.Review, Sandbox: d.Sandbox, Role: cmpRole(d), Spawn: d.Spawn || d.Orchestrator, StepID: d.StepID, Agent: agent,
		OneShot: d.OneShot, RunnerPort: d.RunnerPort,
	}
	g, err := s.checkGrant(g)
	return g, d.Finished, err
}

// perRunServer is the tool set of a run grant with declared results; nil means the shared one.
func (s *Server) perRunServer(g Grant) *mcp.Server {
	if g.RunID != "" && !g.Space && !IsImplicit(g.Results) {
		return s.buildMCPServer(s.toolSetOf(g), g.Results)
	}
	return nil
}

// cmpRole is a stored grant's role: a grant from before roles ran as a step.
func cmpRole(d grantDoc) string {
	if d.Role == "" {
		return RoleStep
	}
	return d.Role
}
