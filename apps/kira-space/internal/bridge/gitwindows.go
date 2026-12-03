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

// nativeClientID and nativeLabel identify the native graph's gitsession.Conn for attribution (oplog) only,
// never trust: there is no pairing here.
const (
	nativeClientID = "kira-native"
	nativeLabel    = "Kira Space"
)

// newStreamConnID mints a per-window gitsession.ConnID; it only keys this window's repo holds and walk state.
func newStreamConnID() gitsession.ConnID {
	buf := make([]byte, 16)
	_, _ = rand.Read(buf) // crypto/rand.Read never fails.
	return gitsession.ConnID(hex.EncodeToString(buf))
}

// patchTouchesRestrictedField reports whether patch sets a field repoSettings.set must refuse from a renderer:
// the worktree prepare script and base path, which only Kira Space writes (the ADE repo config).
func patchTouchesRestrictedField(patch gitrpc.RepoSettingsPatchWire) bool {
	return patch.WorktreePrepareScript != nil || patch.WorktreeBasePath != nil
}

func errRestrictedSetting() error {
	return ipcerr.T(ipcerr.CodeReadOnly, "backend.space.gitrpc.fieldUnavailable.body", nil)
}

// CredentialAsker is the relay a window's credential prompts go to (gitcred.Relay).
type CredentialAsker interface {
	AskFrom(ctx context.Context, origin, source string, req gitaskpass.Request) (string, bool)
}

// GitWindows owns one gitsession.Conn per window key, shared by GitService and the window's graph plane. It
// lives until Close (final) or Reset (page boot). Not bound: a page must not be able to call Close.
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

// NewGitWindows builds the registry; events receives every git event as kira:git:<event>.
func NewGitWindows(router *gitrpc.Router, relay CredentialAsker, events appevent.Emitter) *GitWindows {
	return &GitWindows{router: router, relay: relay, events: events, byKey: map[string]*gitWindow{}, closed: map[string]bool{}}
}

// get returns the window's Conn, creating it on first use; the empty key is valid (flow harness). A closed
// window answers E_CONFLICT, like the graph plane, so a late call cannot create a Conn nothing closes.
func (g *GitWindows) get(key string) (*gitWindow, error) {
	g.mu.Lock()
	defer g.mu.Unlock()
	if g.closed[key] {
		return nil, ipcerr.T(ipcerr.CodeConflict, "backend.space.gitrpc.repoNotOpen.body", nil)
	}
	return g.getLocked(key), nil
}

// lookup returns the window's Conn only if one exists. A stream for a closed window must not
// resurrect it: nothing would close the new Conn.
func (g *GitWindows) lookup(key string) (*gitWindow, bool) {
	g.mu.Lock()
	defer g.mu.Unlock()
	w, ok := g.byKey[key]
	return w, ok
}

// getLocked creates the Conn with credential prompts routed to the relay tagged with key.
func (g *GitWindows) getLocked(key string) *gitWindow {
	if w, ok := g.byKey[key]; ok {
		return w
	}
	conn := gitsession.NewConn(newStreamConnID(), nativeClientID, nativeLabel, nil)
	conn.Module = oplog.ModuleGit
	conn.RouteCredentials(func(ctx context.Context, req gitaskpass.Request) (string, bool) {
		return g.relay.AskFrom(ctx, key, nativeLabel, req)
	})
	// Auto-fetch stays off: a periodic `git fetch --prune` is a network write the user never asked for.
	conn.DisableAutoFetch()
	w := &gitWindow{conn: conn, handlers: g.router.ForConn(conn)}
	conn.SetEmit(func(method string, payload any) {
		g.events.EmitTo(key, GitEventPrefix+method, payload)
	})
	g.byKey[key] = w
	return w
}

// Close releases the window's Conn and every hold on it, and refuses later calls on key until Reset.
// Idempotent.
func (g *GitWindows) Close(key string) {
	g.drop(key, true)
}

// Reset releases the window's Conn like Close, then lets the key create a fresh one: a page boot.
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
