// Package in lists what the core asks of the Go block: one interface per group. See package door
// for the rules every method follows.
package in

import (
	"context"
	"reflect"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
)

// Key is served by the program that holds the block, not by the block.
type Key interface {
	// Read answers before Start only.
	Read(context.Context, door.KeyRead) (door.StorageKey, error)
}

type Life interface {
	Start(context.Context, door.LifeStart) (door.LifeStarted, error)
	// Reconcile drops history and links of tabs and tasks that are gone.
	Reconcile(context.Context, door.LiveRefs) (door.LiveConnections, error)
	Stop(context.Context, door.Empty) (door.Empty, error)
}

type Sessions interface {
	Grant(context.Context, door.SessionGrant) (door.Grant, error)
	Release(context.Context, door.GrantRef) (door.Empty, error)
	Restore(context.Context, door.SessionRef) (door.Restored, error)
	// Keep prunes the database grants of every other session.
	Keep(context.Context, door.SessionSet) (door.Empty, error)
	Port(context.Context, door.Empty) (door.SessionPort, error)
}

type Audit interface {
	ForTask(context.Context, door.AuditQuery) (door.AuditTrail, error)
}

type Approvals interface {
	// Answer fails with NotFound when the approval already resolved.
	Answer(context.Context, door.ApprovalAnswer) (door.Empty, error)
}

type Ops interface {
	// Cancel tries an exec run first, else a database operation, which remembers an early cancel.
	Cancel(context.Context, door.OpRef) (door.OpCancelled, error)
}

type Settings interface {
	Changed(context.Context, door.Settings) (door.Empty, error)
	Check(context.Context, door.ExecSettings) (door.ExecVerdict, error)
}

type Texts interface {
	Changed(context.Context, door.Texts) (door.Empty, error)
}

type Environments interface {
	RunEnv(context.Context, door.EnvBinding) (door.RunEnv, error)
}

type Removed interface {
	Tabs(context.Context, door.IDs) (door.Empty, error)
	Tasks(context.Context, door.IDs) (door.Empty, error)
}

// Groups are all the interfaces above.
var Groups = []reflect.Type{
	reflect.TypeFor[Life](), reflect.TypeFor[Sessions](), reflect.TypeFor[Audit](), reflect.TypeFor[Approvals](),
	reflect.TypeFor[Ops](), reflect.TypeFor[Settings](), reflect.TypeFor[Texts](), reflect.TypeFor[Environments](),
	reflect.TypeFor[Removed](), reflect.TypeFor[Key](),
}

// Rows are the methods of every group.
func Rows() []door.Row { return door.Rows(Groups...) }
