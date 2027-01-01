// Package doorwire carries the doors of package door over a sidecar connection. The block's calls
// are host calls, its notices events on the channel of their wire name, so they keep their order
// among themselves and with push events. The core's calls are bound methods of the Door services.
package doorwire

import (
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/in"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
)

// Prefix starts every door name: call, notice channel and bound service.
const Prefix = "Door"

// IsDoor reports a door name, which never reaches a window.
func IsDoor(name string) bool { return strings.HasPrefix(name, Prefix) }

// Core is the block's view of the core: one value per group of package out, and the events. Its
// fields keep blockcore.Out's order, so the two convert.
type Core struct {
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

// Block is what the core asks of the block: one value per group of package in.
type Block struct {
	Life         in.Life
	Sessions     in.Sessions
	Audit        in.Audit
	Approvals    in.Approvals
	Ops          in.Ops
	Settings     in.Settings
	Texts        in.Texts
	Environments in.Environments
	Removed      in.Removed
}

// The service types below give each group its wire name: boundmethods reads the type name and the
// methods of the embedded interface.
type (
	DoorLife         struct{ in.Life }
	DoorSessions     struct{ in.Sessions }
	DoorAudit        struct{ in.Audit }
	DoorApprovals    struct{ in.Approvals }
	DoorOps          struct{ in.Ops }
	DoorSettings     struct{ in.Settings }
	DoorTexts        struct{ in.Texts }
	DoorEnvironments struct{ in.Environments }
	DoorRemoved      struct{ in.Removed }
	// DoorKey is the program's own: it is not part of Block.
	DoorKey struct{ in.Key }
)

// In lists b as services to bind.
func In(b Block) []any {
	return []any{
		DoorLife{b.Life}, DoorSessions{b.Sessions}, DoorAudit{b.Audit}, DoorApprovals{b.Approvals},
		DoorOps{b.Ops}, DoorSettings{b.Settings}, DoorTexts{b.Texts}, DoorEnvironments{b.Environments},
		DoorRemoved{b.Removed},
	}
}
