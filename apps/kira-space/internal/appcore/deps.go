// Package appcore holds Deps, embedded by value into each bound service.
package appcore

import (
	"database/sql"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/maskreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/maskrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/tree"
	"github.com/kirathecat/kira-studio/internal/appevent"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// Emitter is the push seam to the renderer, implemented by internal/shell so bridge imports no
// Wails.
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

	Connections *connections.Service
	// ConnectionFiles is the source of every connection's config.
	ConnectionFiles *connfiles.Loader
	Tree            *tree.Service
	Router          *adapterhost.Router
	// Environments is the one precedence of environment over collection variables, the gated reveal
	// and stage 2 of {{name}} substitution, gRPC targets included.
	Environments *environments.Service
	// MaskRules is the Privacy-tab surface and the DB MCP server's masking seam.
	MaskRules *maskrules.Service
	// MaskReview is the MCP gate's withheld columns and the Privacy tab list.
	MaskReview *maskreview.Service
}
