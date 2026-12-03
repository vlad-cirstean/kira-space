package dbmcp

import (
	"context"
	"fmt"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
)

// KeptStore is dbmcp's view of the kept variable store: *keptvars.Store.
type KeptStore interface {
	agentapi.KeptReader
	// Meta is a live entry's metadata without its value.
	Meta(scope, name string) (keptvars.Meta, bool)
	List(scope string) []keptvars.Meta
	// Put stores a value a script kept, after the response is final.
	Put(p keptvars.Put) (keptvars.Meta, error)
	// Clear removes entries by id, such as an input replaced by a one-time value.
	Clear(ids ...string) int
	// Retention is how long a value kept now lives.
	Retention() time.Duration
	// OnRemove calls fn once, with the first removal among ids.
	OnRemove(ids []string, fn func(keptvars.Removal)) (stop func())
}

// externalKeptScope is the external server's one scope: its stateless transport has no client
// identity.
const externalKeptScope = "external"

// KeptScopeOf is the kept-variable scope of an agent session.
func KeptScopeOf(sessionID string) string { return "session:" + sessionID }

// keptScope is ctx's call scope: the agent session's or the external one.
func keptScope(ctx context.Context) string {
	if id := originFrom(ctx).SessionID; id != "" {
		return KeptScopeOf(id)
	}
	return externalKeptScope
}

type keptListEntry struct {
	Name             string         `json:"name"`
	Type             string         `json:"type"`
	Items            int            `json:"items"`
	Secret           bool           `json:"secret"`
	Source           keptListSource `json:"source"`
	ExpiresInSeconds int            `json:"expiresInSeconds"`
}

type keptListSource struct {
	Kind string `json:"kind"`
	Tool string `json:"tool,omitempty"`
}

// keptGoneError ends an approval wait: a kept variable the request uses left the store.
type keptGoneError struct {
	name   string
	reason keptvars.Reason
	// user marks a user-supplied value; the user is asked again when the agent repeats.
	user bool
}

func (e *keptGoneError) why() string {
	switch e.reason {
	case keptvars.ReasonCleared:
		return "was cleared by the user"
	case keptvars.ReasonReplaced:
		return "was replaced"
	case keptvars.ReasonEnded, keptvars.ReasonQuit:
		return "ended with the session"
	}
	return "expired"
}

func (e *keptGoneError) Error() string {
	if e.user {
		return fmt.Sprintf("temporary variable %q %s while waiting for approval; nothing was sent. Repeat the request with the same inputs; the user will be asked again.", e.name, e.why())
	}
	return fmt.Sprintf("temporary variable %q %s while waiting for approval; nothing was sent. Produce it again, then repeat the request.", e.name, e.why())
}

// queryText is the wording for run_query, where a statement ran or did not.
func (e *keptGoneError) queryText() string {
	return fmt.Sprintf("temporary variable %q %s while waiting for approval; nothing ran. Produce it again, then repeat the query.", e.name, e.why())
}

// watchKept cancels when a kept variable leaves the store, so no card offers Send for a gone value;
// call stop.
func (s *Server) watchKept(ctx context.Context, uses []agentapi.KeptUse) (context.Context, func()) {
	if len(uses) == 0 || s.cfg.Kept == nil {
		return ctx, func() {}
	}
	// A use with no id is not yet user-supplied: nothing to watch.
	byID := make(map[string]agentapi.KeptUse, len(uses))
	ids := make([]string, 0, len(uses))
	for _, u := range uses {
		if u.ID != "" {
			byID[u.ID] = u
			ids = append(ids, u.ID)
		}
	}
	if len(ids) == 0 {
		return ctx, func() {}
	}
	ctx2, cancel := context.WithCancelCause(ctx)
	unwatch := s.cfg.Kept.OnRemove(ids, func(r keptvars.Removal) {
		u := byID[r.ID]
		cancel(&keptGoneError{name: u.Name, reason: r.Reason, user: u.Source.Kind == keptvars.SourceUser})
	})
	return ctx2, func() { unwatch(); cancel(nil) }
}
