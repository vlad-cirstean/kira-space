package doorwire

import (
	"context"
	"errors"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/internal/sidecar"
)

// oversizeApproval is the reason an approval too large to send is denied.
const oversizeApproval = "the approval is too large to show"

// gitStopWait bounds the wait for what a stopped git printed.
const gitStopWait = 3 * time.Second

// wire is the block's end of the out door.
type wire struct {
	server *sidecar.Server
	// deny refuses the block's own pending approval ref.
	deny func(ref, reason string)
}

// Out asks the core over server. deny answers no to an approval that cannot be sent, so an agent
// does not wait for one nobody sees; it runs on its own goroutine, as Put is called under the
// queue's lock.
func Out(server *sidecar.Server, deny func(ref, reason string)) Core {
	w := &wire{server: server, deny: deny}
	return Core{
		Settings: settings{w}, Ops: ops{w}, Scripts: scripts{w}, Git: git{w}, Installer: installer{w},
		Auth: auth{w}, Docker: docker{w}, Tasks: tasks{w}, UserEnv: userEnv{w}, Approvals: approvalsOut{w},
		Prompts: prompts{w}, DbOps: dbOps{w}, Connections: connections{w}, Processes: processes{w},
		Events: server.Events(),
	}
}

func call[R any](ctx context.Context, w *wire, method string, args any) (R, error) {
	var result R
	err := w.server.Call(ctx, method, args, &result)
	return result, err
}

// notice sends one notice; the server logs what it drops.
func (w *wire) notice(method string, args any) error { return w.server.Notice(method, args) }

type (
	settings     struct{ w *wire }
	ops          struct{ w *wire }
	scripts      struct{ w *wire }
	git          struct{ w *wire }
	installer    struct{ w *wire }
	auth         struct{ w *wire }
	docker       struct{ w *wire }
	tasks        struct{ w *wire }
	userEnv      struct{ w *wire }
	approvalsOut struct{ w *wire }
	prompts      struct{ w *wire }
	dbOps        struct{ w *wire }
	connections  struct{ w *wire }
	processes    struct{ w *wire }
)

func (s settings) Get(ctx context.Context, a door.Empty) (door.Settings, error) {
	return call[door.Settings](ctx, s.w, "DoorSettings.Get", a)
}
func (s settings) SetServerEnabled(ctx context.Context, a door.ServerEnabled) (door.Empty, error) {
	return call[door.Empty](ctx, s.w, "DoorSettings.SetServerEnabled", a)
}

func (o ops) Start(ctx context.Context, a door.OpStart) (door.Empty, error) {
	return call[door.Empty](ctx, o.w, "DoorOps.Start", a)
}
func (o ops) Finish(ctx context.Context, a door.OpFinish) (door.Empty, error) {
	return call[door.Empty](ctx, o.w, "DoorOps.Finish", a)
}

func (s scripts) Exposed(ctx context.Context, a door.Empty) (door.ExposedScripts, error) {
	return call[door.ExposedScripts](ctx, s.w, "DoorScripts.Exposed", a)
}
func (s scripts) Plan(ctx context.Context, a door.ScriptPlanArgs) (door.ScriptPlan, error) {
	return call[door.ScriptPlan](ctx, s.w, "DoorScripts.Plan", a)
}
func (s scripts) Start(ctx context.Context, a door.ScriptStart) (door.ScriptStarted, error) {
	return call[door.ScriptStarted](ctx, s.w, "DoorScripts.Start", a)
}
func (s scripts) Run(ctx context.Context, a door.ScriptRunRef) (door.ScriptRunFound, error) {
	return call[door.ScriptRunFound](ctx, s.w, "DoorScripts.Run", a)
}
func (s scripts) Wait(ctx context.Context, a door.ScriptRunRef) (door.ScriptRunResult, error) {
	return call[door.ScriptRunResult](ctx, s.w, "DoorScripts.Wait", a)
}
func (s scripts) Log(ctx context.Context, a door.ScriptLogArgs) (door.ScriptLog, error) {
	return call[door.ScriptLog](ctx, s.w, "DoorScripts.Log", a)
}
func (s scripts) Live(ctx context.Context, a door.Empty) (door.ScriptLiveRuns, error) {
	return call[door.ScriptLiveRuns](ctx, s.w, "DoorScripts.Live", a)
}
func (s scripts) Stop(ctx context.Context, a door.ScriptRunRef) (door.Empty, error) {
	return call[door.Empty](ctx, s.w, "DoorScripts.Stop", a)
}

func (g git) Plan(ctx context.Context, a door.GitPlanArgs) (door.GitPlan, error) {
	return call[door.GitPlan](ctx, g.w, "DoorGit.Plan", a)
}

// Run keeps the outcome of a cancelled run, as the core's adapter returns it in process.
func (g git) Run(ctx context.Context, a door.GitRunArgs) (door.GitOutcome, error) {
	var result door.GitOutcome
	err := g.w.server.CallDrain(ctx, "DoorGit.Run", a, &result, gitStopWait)
	return result, err
}
func (g git) ProtectedFiles(ctx context.Context, a door.GitProtectedArgs) (door.GitProtectedFiles, error) {
	return call[door.GitProtectedFiles](ctx, g.w, "DoorGit.ProtectedFiles", a)
}
func (g git) WriteProtected(ctx context.Context, a door.GitWriteTarget) (door.GitWriteVerdict, error) {
	return call[door.GitWriteVerdict](ctx, g.w, "DoorGit.WriteProtected", a)
}

func (i installer) Status(ctx context.Context, a door.Empty) (door.InstallStatus, error) {
	return call[door.InstallStatus](ctx, i.w, "DoorInstaller.Status", a)
}
func (i installer) Command(ctx context.Context, a door.InstallServer) (door.InstallCommand, error) {
	return call[door.InstallCommand](ctx, i.w, "DoorInstaller.Command", a)
}
func (i installer) Install(ctx context.Context, a door.InstallServer) (door.InstallResult, error) {
	return call[door.InstallResult](ctx, i.w, "DoorInstaller.Install", a)
}

func (x auth) Authorize(ctx context.Context, a door.AuthorizeArgs) (door.Authorization, error) {
	return call[door.Authorization](ctx, x.w, "DoorAuth.Authorize", a)
}

func (d docker) Contexts(ctx context.Context, a door.Empty) (door.DockerContexts, error) {
	return call[door.DockerContexts](ctx, d.w, "DoorDocker.Contexts", a)
}

func (t tasks) Title(ctx context.Context, a door.TaskRef) (door.TaskTitle, error) {
	return call[door.TaskTitle](ctx, t.w, "DoorTasks.Title", a)
}

func (u userEnv) Get(ctx context.Context, a door.Empty) (door.UserEnv, error) {
	return call[door.UserEnv](ctx, u.w, "DoorUserEnv.Get", a)
}

func (p approvalsOut) Put(a door.Approval) {
	if err := p.w.notice("DoorApprovals.Put", a); errors.Is(err, sidecar.ErrEventTooLarge) && p.w.deny != nil {
		ref := strings.TrimPrefix(a.ID, a.Kind+":")
		go p.w.deny(ref, oversizeApproval)
	}
}
func (p approvalsOut) Remove(a door.ApprovalRef) { _ = p.w.notice("DoorApprovals.Remove", a) }

func (p prompts) Open(a door.PromptOpen) { _ = p.w.notice("DoorPrompts.Open", a) }
func (p prompts) Close(a door.PromptRef) { _ = p.w.notice("DoorPrompts.Close", a) }

func (d dbOps) Started(a door.DbOpStarted) { _ = d.w.notice("DoorDbOps.Started", a) }
func (d dbOps) Ended(a door.DbOpEnded)     { _ = d.w.notice("DoorDbOps.Ended", a) }

func (c connections) Removed(a door.IDs) { _ = c.w.notice("DoorConnections.Removed", a) }

func (p processes) Track(a door.Process) { _ = p.w.notice("DoorProcesses.Track", a) }
