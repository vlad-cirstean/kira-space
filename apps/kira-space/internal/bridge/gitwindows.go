package bridge

import (
	"context"
	"crypto/rand"
	"encoding/hex"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitaskpass"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitrpc"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// nativeClientID and nativeLabel attribute the native graph's Conn in the op log; no pairing, no
// trust.
const (
	nativeClientID = "kira-native"
	nativeLabel    = "Kira Space"
)

// newStreamConnID keys a window's repo holds and walk state.
func newStreamConnID() gitsession.ConnID {
	buf := make([]byte, 16)
	_, _ = rand.Read(buf) // crypto/rand.Read never fails.
	return gitsession.ConnID(hex.EncodeToString(buf))
}

// patchTouchesRestrictedField flags patches setting what only Kira Space writes: the worktree
// prepare script and base path.
func patchTouchesRestrictedField(patch gitrpc.RepoSettingsPatchWire) bool {
	return patch.WorktreePrepareScript != nil || patch.WorktreeBasePath != nil
}

func errRestrictedSetting() error {
	return ipcerr.T(ipcerr.CodeReadOnly, "backend.space.gitrpc.fieldUnavailable.body", nil)
}

// CredentialAsker is the relay a window's credential prompts go to.
type CredentialAsker interface {
	AskFrom(ctx context.Context, origin, source string, req gitaskpass.Request) (string, bool)
}

// GitWindows owns one Conn per window key until Close or Reset; unbound, so a page cannot Close.
type GitWindows struct {
	router *gitrpc.Router
	relay  CredentialAsker
	events appevent.Emitter

	mu     sync.Mutex
	byKey  map[string]*gitWindow
	closed map[string]bool // keys whose window closed; only Reset revives one
}

type gitWindow struct {
	conn     *gitsession.Conn
	handlers gitrpc.Handlers
}

// NewGitWindows builds the registry; events receives each git event as kira:git:<event>.
func NewGitWindows(router *gitrpc.Router, relay CredentialAsker, events appevent.Emitter) *GitWindows {
	return &GitWindows{router: router, relay: relay, events: events, byKey: map[string]*gitWindow{}, closed: map[string]bool{}}
}

// get returns the window's Conn, creating it on first use; a closed window answers E_CONFLICT.
func (g *GitWindows) get(key string) (*gitWindow, error) {
	g.mu.Lock()
	defer g.mu.Unlock()
	if g.closed[key] {
		return nil, ipcerr.T(ipcerr.CodeConflict, "backend.space.gitrpc.repoNotOpen.body", nil)
	}
	return g.getLocked(key), nil
}

// lookup returns the Conn only if one exists, so a stream for a closed window cannot resurrect it.
func (g *GitWindows) lookup(key string) (*gitWindow, bool) {
	g.mu.Lock()
	defer g.mu.Unlock()
	w, ok := g.byKey[key]
	return w, ok
}

// getLocked tags credential prompts with key.
func (g *GitWindows) getLocked(key string) *gitWindow {
	if w, ok := g.byKey[key]; ok {
		return w
	}
	conn := gitsession.NewConn(newStreamConnID(), nativeClientID, nativeLabel, nil)
	conn.Module = oplog.ModuleGit
	conn.RouteCredentials(func(ctx context.Context, req gitaskpass.Request) (string, bool) {
		return g.relay.AskFrom(ctx, key, nativeLabel, req)
	})
	// Auto-fetch stays off: a periodic `git fetch --prune` is an unasked network write.
	conn.DisableAutoFetch()
	w := &gitWindow{conn: conn, handlers: g.router.ForConn(conn)}
	conn.SetEmit(func(method string, payload any) {
		g.events.EmitTo(key, GitEventPrefix+method, payload)
	})
	g.byKey[key] = w
	return w
}

// Close releases the Conn and refuses later calls until Reset; idempotent.
func (g *GitWindows) Close(key string) {
	g.drop(key, true)
}

// Reset is Close, then lets the key create a fresh Conn.
func (g *GitWindows) Reset(key string) {
	g.drop(key, false)
}

func (g *GitWindows) drop(key string, dead bool) {
	g.mu.Lock()
	w, ok := g.byKey[key]
	delete(g.byKey, key)
	if dead {
		g.closed[key] = true
	} else {
		delete(g.closed, key)
	}
	g.mu.Unlock()
	if ok {
		w.conn.Close()
	}
}
