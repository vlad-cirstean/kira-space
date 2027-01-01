package dbmcp

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"net/http"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/mcphttp"
	"github.com/kirathecat/kira-studio/internal/tokenauth"
	"github.com/modelcontextprotocol/go-sdk/auth"
)

const (
	// SessionServerName differs from the external "kira-studio" so a user-scope registration never
	// shadows it.
	SessionServerName = "kira-studio-session"
	// SessionAllowTool allows every tool of the session server (server-level allow rule).
	SessionAllowTool = "mcp__" + SessionServerName

	// sessionCallTimeout is the longest an MCP tool holds a call (two 10 min approvals plus run and
	// margin), as the harness's MCPCallTimeout.
	sessionCallTimeout = 35 * time.Minute
)

// Scope is which tools a session server lists to one agent session.
type Scope string

const (
	// ScopeFull lists every tool of the server: the session's step asked for db_mcp.
	ScopeFull Scope = ""
	// ScopeGit lists only exec, limited to git: every other task session gets it.
	ScopeGit Scope = "git"
)

// SessionIdentity names the agent session behind a call on the session server.
type SessionIdentity struct {
	SessionID, TaskID, StepID, RunID, Cwd string
	Scope                                 Scope
	// RunnerPort, when set, routes the agent through the runner's DB proxy on that loopback port;
	// the grant then persists (SessionPool.Store) so its token outlives this process.
	RunnerPort int
}

type sessionToken struct {
	id         uint64
	hash, salt []byte
	identity   SessionIdentity
	// ctx ends when the token is revoked, ending calls in flight with it.
	ctx    context.Context
	cancel context.CancelFunc
}

// SessionTokens is the table of live per-launch tokens; hashes live in memory only.
type SessionTokens struct {
	mu      sync.RWMutex
	seq     uint64
	entries []sessionToken
}

func (t *SessionTokens) add(hash, salt []byte, id SessionIdentity) uint64 {
	t.mu.Lock()
	defer t.mu.Unlock()
	t.seq++
	ctx, cancel := context.WithCancel(context.Background())
	t.entries = append(t.entries, sessionToken{id: t.seq, hash: hash, salt: salt, identity: id, ctx: ctx, cancel: cancel})
	return t.seq
}

func (t *SessionTokens) remove(id uint64) {
	t.mu.Lock()
	defer t.mu.Unlock()
	kept := t.entries[:0]
	for _, e := range t.entries {
		if e.id != id {
			kept = append(kept, e)
		} else {
			e.cancel()
		}
	}
	t.entries = kept
}

func (t *SessionTokens) clear() {
	t.mu.Lock()
	defer t.mu.Unlock()
	for _, e := range t.entries {
		e.cancel()
	}
	t.entries = nil
}

// Len is the number of live tokens.
func (t *SessionTokens) Len() int {
	t.mu.RLock()
	defer t.mu.RUnlock()
	return len(t.entries)
}

func (t *SessionTokens) lookup(presented string) (sessionToken, bool) {
	t.mu.RLock()
	defer t.mu.RUnlock()
	for _, e := range t.entries {
		if tokenauth.Verify(presented, e.hash, e.salt) {
			return e, true
		}
	}
	return sessionToken{}, false
}

const sessionUserPrefix = "session:"

// TokenInfo.Extra keys of a verified session token.
const (
	sessionExtraKey = "identity"
	sessionCtxKey   = "ctx"
)

// verifier authenticates only live session tokens; the external token never matches.
func (t *SessionTokens) verifier() auth.TokenVerifier {
	return func(_ context.Context, token string, _ *http.Request) (*auth.TokenInfo, error) {
		e, ok := t.lookup(token)
		if !ok {
			return nil, auth.ErrInvalidToken
		}
		return &auth.TokenInfo{
			UserID:     sessionUserPrefix + e.identity.SessionID,
			Expiration: time.Now().Add(24 * time.Hour),
			Extra:      map[string]any{sessionExtraKey: e.identity, sessionCtxKey: e.ctx},
		}, nil
	}
}

// SessionFrom returns the agent session behind the call in ctx; false for an external client.
func SessionFrom(ctx context.Context) (SessionIdentity, bool) {
	return sessionOf(auth.TokenInfoFromContext(ctx))
}

func sessionOf(info *auth.TokenInfo) (SessionIdentity, bool) {
	if info == nil {
		return SessionIdentity{}, false
	}
	id, ok := info.Extra[sessionExtraKey].(SessionIdentity)
	return id, ok
}

// SessionPool owns the session-only server: loopback, ephemeral port, session tokens; first grant
// starts it, last release closes it.
type SessionPool struct {
	build     func(*SessionTokens) Config
	approvals *ApprovalBroker
	log       *slog.Logger
	// OnEnd ends the session's kept variables on release; set before the first Grant.
	OnEnd func(sessionID string)
	// Store keeps the grants of runner agents across restarts; set before the first Grant. Nil
	// refuses them.
	Store tokenauth.Store

	tokens SessionTokens

	mu     sync.Mutex
	srv    *Server
	grants int
	closed bool
}

// NewSessionPool returns a pool; the pool overrides build's Sessions and Port and clears Token.
func NewSessionPool(approvals *ApprovalBroker, build func(*SessionTokens) Config) *SessionPool {
	return &SessionPool{build: build, approvals: approvals, log: slog.Default()}
}

// Grant mints a token and MCP entry for one agent; release is idempotent, closing the server last.
func (p *SessionPool) Grant(id SessionIdentity) (door.Grant, func(), error) {
	if id.SessionID == "" {
		return door.Grant{}, nil, errors.New("dbmcp: session grant needs a session id")
	}
	plain, hash, salt, err := tokenauth.Mint()
	if err != nil {
		return door.Grant{}, nil, fmt.Errorf("dbmcp: mint session token: %w", err)
	}
	if id.RunnerPort != 0 && p.Store == nil {
		return door.Grant{}, nil, errors.New("dbmcp: a runner grant needs a grant store")
	}
	p.mu.Lock()
	defer p.mu.Unlock()
	if err := p.startLocked(); err != nil {
		return door.Grant{}, nil, err
	}
	if id.RunnerPort != 0 {
		if err := p.persist(id, hash, salt); err != nil {
			return door.Grant{}, nil, fmt.Errorf("dbmcp: store session grant: %w", err)
		}
	}
	tokenID := p.tokens.add(hash, salt, id)
	p.grants++
	url := p.srv.URL()
	if id.RunnerPort != 0 {
		url = fmt.Sprintf("http://127.0.0.1:%d%s", id.RunnerPort, mcphttp.Path)
	}
	entry := door.Grant{
		Name:      SessionServerName,
		URL:       url,
		Headers:   door.SecretMap{"Authorization": door.Secret("Bearer " + plain)},
		TimeoutMs: sessionCallTimeout.Milliseconds(),
	}
	var once sync.Once
	return entry, func() { once.Do(func() { p.release(tokenID, id, hash) }) }, nil
}

// startLocked starts the server when it is not running; p.mu is held.
func (p *SessionPool) startLocked() error {
	if p.closed {
		return errors.New("dbmcp: session server is shut down")
	}
	if p.srv != nil {
		return nil
	}
	cfg := p.build(&p.tokens)
	cfg.Token, cfg.Sessions, cfg.Port = nil, &p.tokens, EphemeralPort
	srv, err := New(cfg)
	if err != nil {
		return err
	}
	go func() {
		if err := srv.Serve(); err != nil {
			p.log.Warn("db mcp session server", "scope", "dbmcp", "err", err)
		}
	}()
	p.srv = srv
	return nil
}

func (p *SessionPool) release(tokenID uint64, id SessionIdentity, hash []byte) {
	p.tokens.remove(tokenID)
	if id.RunnerPort != 0 {
		_ = p.Store.Delete(id.SessionID, tokenauth.KindDB, hash)
	}
	p.approvals.AbandonSession(id.SessionID)
	if p.OnEnd != nil {
		p.OnEnd(id.SessionID)
	}
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.grants > 0 {
		p.grants--
	}
	if p.grants == 0 && p.srv != nil {
		_ = p.srv.Close()
		p.srv = nil
	}
}

// Close revokes every token, abandons session approvals and stops the server; later grants fail.
func (p *SessionPool) Close() {
	p.mu.Lock()
	defer p.mu.Unlock()
	p.closed = true
	p.tokens.clear()
	p.grants = 0
	p.approvals.AbandonSessions()
	if p.srv != nil {
		_ = p.srv.Close()
		p.srv = nil
	}
}

// Running reports whether the session server is listening.
func (p *SessionPool) Running() bool {
	p.mu.Lock()
	defer p.mu.Unlock()
	return p.srv != nil
}

// URL is the session server's endpoint, "" when not running.
func (p *SessionPool) URL() string {
	p.mu.Lock()
	defer p.mu.Unlock()
	if p.srv == nil {
		return ""
	}
	return p.srv.URL()
}
