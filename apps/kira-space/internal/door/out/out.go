// Package out lists what the Go block asks of the core: one interface per group, plus the push
// channels it emits. See package door for the rules every method follows.
package out

import (
	"context"
	"reflect"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/appevent"
)

// Events carries the block's push events.
type Events = appevent.Emitter

// Channels are the push channels the block emits.
var Channels = []string{
	"kira:connection:state",
	"kira:connection:metadataInvalidated",
	"kira:connections:changed",
	"kira:connectionConfig:changed",
	"kira:connection:filtersChanged",
	"kira:schema:changed",
	"kira:grpc:call",
	"kira:maskRules:changed",
	"kira:api:dataChanged",
	"kira:environments:changed",
	"kira:savedQueries:changed",
	"kira:filterHistory:changed",
	"kira:kept:changed",
	door.ChannelDbAudit,
}

// ApprovalKinds are the approval kinds the block raises, so the core sends those answers to it.
var ApprovalKinds = []string{
	door.ApprovalDbQuery, door.ApprovalDbResponse, door.ApprovalDbExemption, door.ApprovalScriptRun,
	door.ApprovalExecRun, door.ApprovalExecResponse,
}

type Settings interface {
	Get(context.Context, door.Empty) (door.Settings, error)
	// SetServerEnabled stores the flag; the core then sends `settings changed`.
	SetServerEnabled(context.Context, door.ServerEnabled) (door.Empty, error)
}

type Ops interface {
	Start(context.Context, door.OpStart) (door.Empty, error)
	Finish(context.Context, door.OpFinish) (door.Empty, error)
}

type Scripts interface {
	Exposed(context.Context, door.Empty) (door.ExposedScripts, error)
	Plan(context.Context, door.ScriptPlanArgs) (door.ScriptPlan, error)
	Start(context.Context, door.ScriptStart) (door.ScriptStarted, error)
	Run(context.Context, door.ScriptRunRef) (door.ScriptRunFound, error)
	// Wait returns when the run ends; it has no time limit of its own.
	Wait(context.Context, door.ScriptRunRef) (door.ScriptRunResult, error)
	Log(context.Context, door.ScriptLogArgs) (door.ScriptLog, error)
	Live(context.Context, door.Empty) (door.ScriptLiveRuns, error)
	Stop(context.Context, door.ScriptRunRef) (door.Empty, error)
}

// Git answers E_UNAVAILABLE for Plan and Run until the task board is up.
type Git interface {
	Plan(context.Context, door.GitPlanArgs) (door.GitPlan, error)
	// Run has no time limit of its own.
	Run(context.Context, door.GitRunArgs) (door.GitOutcome, error)
	ProtectedFiles(context.Context, door.GitProtectedArgs) (door.GitProtectedFiles, error)
	WriteProtected(context.Context, door.GitWriteTarget) (door.GitWriteVerdict, error)
}

type Installer interface {
	Status(context.Context, door.Empty) (door.InstallStatus, error)
	Command(context.Context, door.InstallServer) (door.InstallCommand, error)
	// Install has no time limit of its own.
	Install(context.Context, door.InstallServer) (door.InstallResult, error)
}

type Auth interface {
	// Authorize shares one grace window over the whole app; it has no time limit of its own.
	Authorize(context.Context, door.AuthorizeArgs) (door.Authorization, error)
}

type Docker interface {
	Contexts(context.Context, door.Empty) (door.DockerContexts, error)
}

type Tasks interface {
	Title(context.Context, door.TaskRef) (door.TaskTitle, error)
}

type UserEnv interface {
	Get(context.Context, door.Empty) (door.UserEnv, error)
}

type Approvals interface {
	Put(door.Approval)
	Remove(door.ApprovalRef)
}

type Prompts interface {
	Open(door.PromptOpen)
	Close(door.PromptRef)
}

type DbOps interface {
	Started(door.DbOpStarted)
	Ended(door.DbOpEnded)
}

type Connections interface {
	Removed(door.IDs)
}

type Processes interface {
	Track(door.Process)
}

// Groups are all the interfaces above.
var Groups = []reflect.Type{
	reflect.TypeFor[Settings](), reflect.TypeFor[Ops](), reflect.TypeFor[Scripts](), reflect.TypeFor[Git](),
	reflect.TypeFor[Installer](), reflect.TypeFor[Auth](), reflect.TypeFor[Docker](), reflect.TypeFor[Tasks](),
	reflect.TypeFor[UserEnv](), reflect.TypeFor[Approvals](), reflect.TypeFor[Prompts](), reflect.TypeFor[DbOps](),
	reflect.TypeFor[Connections](), reflect.TypeFor[Processes](),
}

// Rows are the methods of every group.
func Rows() []door.Row { return door.Rows(Groups...) }
