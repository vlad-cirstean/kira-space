package model

import (
	"encoding/json"

	"github.com/kirathecat/kira-studio/internal/appstorage"
)

// Go validates only the envelope it owns: kind is in RenderableTabKinds and State parses as a JSON
// object.
type TabRecord struct {
	ID string `json:"id"`
	// ConnectionID scopes a database-module tab to its connection; nil for every other kind.
	ConnectionID *string         `json:"connectionId,omitempty"`
	Path         string          `json:"path"`
	Kind         string          `json:"kind"`
	State        json.RawMessage `json:"state"`
	Order        int             `json:"order"`
	Active       bool            `json:"active"`
	// WorkspaceID scopes repository tabs and terminals; database-module kinds carry none.
	WorkspaceID *string `json:"workspaceId"`
}

// dbTabKinds is the database-module vocabulary (tabs.ts's RENDERABLE_TAB_KINDS minus the workbench
// kinds).
var dbTabKinds = map[string]bool{
	"data": true, "definition": true, "console": true, "document": true,
	"keyvalue": true, "stream": true, "browse": true,
	"http-request": true,
	"grpc-request": true,
	// Legacy rows ("variable-set", "environments") restore as the environments editor; drop with
	// tabKinds.ts's mapping at v0.4.0.
	"variable-set": true,
	"environments": true,
	// The environments editor; omitting this line drops its rows on restore.
	"environments-editor": true,
}

// spaceTabKinds is the repository workbench kinds plus the shared workbench kinds (terminal,
// script-run).
var spaceTabKinds = map[string]bool{
	"repo-graph":      true,
	"repo-file":       true,
	"local-file":      true,
	"repo-diff":       true,
	"repo-multi-diff": true,
	"terminal":        true,
	"script-run":      true,
}

// RenderableTabKinds is every kind that persists.
var RenderableTabKinds = func() map[string]bool {
	kinds := map[string]bool{}
	for k := range spaceTabKinds {
		kinds[k] = true
	}
	for k := range dbTabKinds {
		kinds[k] = true
	}
	return kinds
}()

// AutomationsWorkspaceID is the workspace id of the Runs module's terminals (automationsModule.ts).
const AutomationsWorkspaceID = "automations"

// IsSessionTabKind reports whether kind never persists across restarts (moves write no row).
func IsSessionTabKind(kind string) bool {
	return kind == "terminal" || kind == "script-run"
}

// IsMovableTab reports whether a tab may move between windows: Studio, API, Runs script-run and
// Runs terminal kinds.
func IsMovableTab(rec TabRecord) bool {
	switch {
	case dbTabKinds[rec.Kind], rec.Kind == "script-run":
		return true
	case rec.Kind == "terminal":
		return rec.WorkspaceID != nil && *rec.WorkspaceID == AutomationsWorkspaceID
	}
	return false
}

// IsRenderableTabKind reports whether kind is one of the renderable tab kinds.
func IsRenderableTabKind(kind string) bool {
	return RenderableTabKinds[kind]
}

// IsJSONObject reports whether raw is valid JSON whose top-level value is an object.
func IsJSONObject(raw []byte) bool {
	return appstorage.IsJSONObject(raw)
}

// Validate asserts the envelope TabsRepo.List enforces on read, plus non-empty identity fields SQL
// does not cover.
func (t TabRecord) Validate() error {
	return appstorage.ValidateTab(appstorage.TabFields{
		ID: t.ID, Path: t.Path, Kind: t.Kind, State: t.State, WorkspaceID: t.WorkspaceID,
	}, IsRenderableTabKind, func(kind string) bool { return !dbTabKinds[kind] })
}
