// Package appcore holds Deps, embedded by value into each bound service.
package appcore

import (
	"database/sql"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// Emitter is the push seam to the renderer; the host implements it, so bridge imports no host.
type Emitter = appevent.Emitter

type Deps struct {
	// Prompts resolves the editable LLM prompt texts.
	Prompts llmprompts.Source
	Repos   *repos.Repos
	// DB is the one application database.
	DB *sql.DB
	// Home is the app data folder (KIRA_SPACE_HOME).
	Home      string
	StartedAt int64 // unix millis, for appInfo-style diagnostics
	Events    Emitter
	// GitRegistry is gitsession's Registry, read by GitHubService for its GitHub-hosts allowlist;
	// nil when unwired.
	GitRegistry *gitsession.Registry
}
