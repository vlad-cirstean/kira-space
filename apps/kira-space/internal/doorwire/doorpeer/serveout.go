//go:build kiratest

// Package doorpeer is the core's end of the doors in Go, for the stand-in that drives the block's
// program in tests until the Rust core does.
package doorpeer

import (
	"context"
	"encoding/json"
	"log/slog"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/doorwire"
	"github.com/kirathecat/kira-studio/internal/sidecar"
)

// boundmethods reads these type names as the groups' wire names.
type (
	DoorSettings    struct{ out.Settings }
	DoorOps         struct{ out.Ops }
	DoorScripts     struct{ out.Scripts }
	DoorGit         struct{ out.Git }
	DoorInstaller   struct{ out.Installer }
	DoorAuth        struct{ out.Auth }
	DoorDocker      struct{ out.Docker }
	DoorTasks       struct{ out.Tasks }
	DoorUserEnv     struct{ out.UserEnv }
	DoorApprovals   struct{ out.Approvals }
	DoorPrompts     struct{ out.Prompts }
	DoorDbOps       struct{ out.DbOps }
	DoorConnections struct{ out.Connections }
	DoorProcesses   struct{ out.Processes }
)

// Core answers a program's doors with a core's adapters.
type Core struct{ bindings *sidecar.Bindings }

// ServeOut wraps core.
func ServeOut(core doorwire.Core) Core {
	return Core{sidecar.NewBindings([]any{
		DoorSettings{core.Settings}, DoorOps{core.Ops}, DoorScripts{core.Scripts}, DoorGit{core.Git},
		DoorInstaller{core.Installer}, DoorAuth{core.Auth}, DoorDocker{core.Docker}, DoorTasks{core.Tasks},
		DoorUserEnv{core.UserEnv}, DoorApprovals{core.Approvals}, DoorPrompts{core.Prompts},
		DoorDbOps{core.DbOps}, DoorConnections{core.Connections}, DoorProcesses{core.Processes},
	})}
}

// Host answers a door call; it is a client's Options.Host.
func (c Core) Host(ctx context.Context, method string, args json.RawMessage) (any, error) {
	return c.bindings.Call(ctx, method, []json.RawMessage{args})
}

// Notice applies an event of a door channel and reports whether it was one. Call it in event order.
func (c Core) Notice(channel string, payload json.RawMessage) bool {
	if !doorwire.IsDoor(channel) {
		return false
	}
	if _, err := c.bindings.Call(context.Background(), channel, []json.RawMessage{payload}); err != nil {
		slog.Error("door notice", "scope", "doors", "channel", channel, "err", err)
	}
	return true
}
