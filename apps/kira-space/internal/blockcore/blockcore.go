// Package blockcore is what the Go block's bound services depend on. It is apart from block, which
// needs the services themselves.
package blockcore

import (
	"database/sql"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/maskreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/maskrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/tree"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// Out is every call the block makes, one field per group of door/out, plus its push events.
type Out struct {
	Events      out.Events
	Settings    out.Settings
	Ops         out.Ops
	Scripts     out.Scripts
	Git         out.Git
	Installer   out.Installer
	Auth        out.Auth
	Docker      out.Docker
	Tasks       out.Tasks
	UserEnv     out.UserEnv
	Approvals   out.Approvals
	Prompts     out.Prompts
	DbOps       out.DbOps
	Connections out.Connections
	Processes   out.Processes
}

// Deps is embedded by value into each bound service of the block.
type Deps struct {
	DB *sql.DB
	// Home is the app data folder (KIRA_SPACE_HOME).
	Home  string
	Repos *repos.BlockRepos
	Out   Out
	// Prompts resolves the editable LLM prompt texts.
	Prompts llmprompts.Source

	Connections *connections.Service
	// ConnectionFiles is the source of every connection's config.
	ConnectionFiles *connfiles.Loader
	Tree            *tree.Service
	Router          *adapterhost.Router
	// Environments is the one precedence of environment over collection variables.
	Environments *environments.Service
	MaskRules    *maskrules.Service
	MaskReview   *maskreview.Service
}
