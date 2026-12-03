package gitrpc

import (
	"context"
	"encoding/json"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// handleRepoCall is the thin dispatch for read handlers: decode params, resolve c's held RepoEntry, call one RepoEntry method, return the result.
// Required-field rules and error mappers vary per handler, so they live in the caller's closures: resolve validates and extracts repoId; call returns its wire-mapped error.
func handleRepoCall[P, R any](
	ctx context.Context,
	c *gitsession.Conn,
	op string,
	params json.RawMessage,
	resolve func(p P) (repoID string, err error),
	call func(ctx context.Context, entry *gitsession.RepoEntry, p P) (R, error),
) (any, error) {
	var p P
	if err := json.Unmarshal(params, &p); err != nil {
		return nil, ipcerr.Contract("gitrpc: %s: invalid params", op)
	}
	repoID, err := resolve(p)
	if err != nil {
		return nil, err
	}
	entry, err := entryFor(c, repoID)
	if err != nil {
		return nil, err
	}
	return call(ctx, entry, p)
}

// handleCall is handleRepoCall's sibling for a handler with no repo to resolve (settings.*): validate params, call straight through. validate may be nil.
func handleCall[P, R any](
	op string,
	params json.RawMessage,
	validate func(p P) error,
	call func(p P) (R, error),
) (any, error) {
	var p P
	if err := json.Unmarshal(params, &p); err != nil {
		return nil, ipcerr.Contract("gitrpc: %s: invalid params", op)
	}
	if validate != nil {
		if err := validate(p); err != nil {
			return nil, err
		}
	}
	return call(p)
}

// requireNonEmpty is the shared "field is required" check; namesAndValues alternates wire name and value ("repoId", p.RepoID, ...).
// A map does not fit: messages list fields in a fixed order and Go map iteration is random.
func requireNonEmpty(op string, namesAndValues ...string) error {
	var missing []string
	for i := 0; i+1 < len(namesAndValues); i += 2 {
		if namesAndValues[i+1] == "" {
			missing = append(missing, namesAndValues[i])
		}
	}
	if len(missing) == 0 {
		return nil
	}
	verb := "is"
	if len(missing) > 1 {
		verb = "are"
	}
	return ipcerr.Contract("gitrpc: %s: %s %s required", op, joinRequired(missing), verb)
}

// joinRequired renders ["repoId", "sha", "branch"] as "repoId, sha and branch".
func joinRequired(names []string) string {
	if len(names) == 1 {
		return names[0]
	}
	return strings.Join(names[:len(names)-1], ", ") + " and " + names[len(names)-1]
}
