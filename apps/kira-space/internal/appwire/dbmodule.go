package appwire

import (
	"context"
	"errors"
	"log/slog"
	"path/filepath"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/block"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/blockcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/localauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/proof"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
	"github.com/kirathecat/kira-studio/internal/docker"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/shell"
)

// wireBlock builds the Go block and takes what the rest of the app reads from it; only its build
// fails.
func (w *Wired) wireBlock(deps *appcore.Deps, opts Options) error {
	w.authorizer = opts.Authorizer
	if w.authorizer == nil {
		w.authorizer = localauth.New(time.Now, localauth.Evaluate, localauth.Available)
	}
	w.execGit = &dbmcp.LateGit{}
	w.dbOps.w = w
	build := opts.Block
	if build == nil {
		build = w.inProcessBlock(*deps, opts)
	}
	surface, err := build(w.blockOut(opts))
	if err != nil {
		return err
	}
	local := surface.Local
	if local == nil {
		return errors.New("appwire: a block outside this process is not supported")
	}
	w.block, w.blockIn = local, surface.In
	*deps = local.Deps()

	w.Router = local.Router()
	// The router's in-process scheduler is the database ops' only event source.
	w.dbSource = w.newDbSource(w.Router.Host())
	w.dbSource.Start()

	w.Connections, w.MaskRules, w.ConnectionConfig = local.Connections, local.MaskRules, local.ConnectionConfig
	w.ConnectionFiles = deps.ConnectionFiles
	w.Tree, w.Console, w.Filters, w.Queries, w.Schema = local.Tree, local.Console, local.Filters, local.Queries, local.Schema
	w.Http, w.Grpc, w.DataGrip = local.Http, local.Grpc, local.DataGrip
	w.Collections, w.Variables, w.VariablesEdit = local.Collections, local.Variables, local.VariablesEdit
	w.Environments, w.ApiConfig = local.Environments, local.ApiConfig
	w.ApiFiles, w.EnvFiles = local.ApiFiles, local.EnvFiles
	w.ResponseHistory, w.GrpcHistory = local.ResponseHistory, local.GrpcHistory
	w.DbMcp, w.DbMcpSessions = local.DbMcp, local.DbMcpSessions
	w.Kept, w.KeptVars, w.Prepared, w.PreparedSvc = local.Kept, local.KeptVars, local.Prepared, local.PreparedSvc
	return nil
}

// inProcessBlock builds the block over the core's own database and objects.
func (w *Wired) inProcessBlock(deps appcore.Deps, opts Options) func(blockcore.Out) (block.Surface, error) {
	return func(out blockcore.Out) (block.Surface, error) {
		return block.New(block.Options{
			DB: opts.DB.DB, Cipher: opts.Cipher, Home: config.KiraSpaceHome(), Port: opts.DbMcpPort, Out: out,
			Old: block.Old{
				Deps: deps, Authorizer: w.authorizer, Prompts: w.Prompts, Approvals: w.Approvals, OpLog: w.Git.opLog,
				Installer: w.installer(opts), UserEnv: opts.UserEnv, ExecGit: w.execGit, DockerContexts: w.dockerContexts,
				AuditChanged: func(taskID string) {
					w.Emitter.Emit(adewire.ChannelDbAudit, adewire.DbAuditEvent{TaskID: taskID})
				},
			},
		})
	}
}

func (w *Wired) installer(opts Options) harness.MCPInstaller {
	if opts.McpInstaller != nil {
		return opts.McpInstaller
	}
	return harness.ActiveInstaller(w.Agents)
}

// newDbSource records the database ops of src in the operation log.
func (w *Wired) newDbSource(src oplog.DbEventSource) *oplog.DbSource {
	repositories := w.Repos
	return oplog.NewDbSource(src, w.Git.opLog, repositories.OpLog.PruneCategory,
		func(id string) string {
			if c, err := repositories.Connections.Get(id); err == nil && c != nil {
				return c.Name
			}
			return ""
		},
		func() int {
			s, err := repositories.Settings.GetAll()
			if err != nil {
				return model.DefaultSettings().Advanced.OpLogRetentionDays
			}
			return s.Advanced.OpLogRetentionDays
		})
}

// startBlock builds docker, starts the block and then drops what belongs to tabs and tasks that are
// gone.
func (w *Wired) startBlock(opts Options) {
	deps := w.Deps
	w.Docker = &bridge.DockerService{BoundService: docker.NewBoundService(deps.Events, dockerOptions(opts, deps.Repos.DockerRestore)...)}
	docker.StartRestoreBound(w.Docker.BoundService)
	// The ops tools read live runs, so the server starts after the run service.
	w.block.BindScripts(bridge.NewScriptRunControl(w.runs), bridge.NewScriptControl(w.runs))
	if _, err := w.blockIn.Life.Start(context.Background(), door.LifeStart{}); err != nil {
		slog.Warn("start the block", "scope", "startup", "err", err)
	}
	w.reconcileBlock()
	// Return freed pages once the freelist is worth reclaiming; no-op while auto_vacuum is NONE.
	if err := (&repos.Maintenance{DB: opts.DB.DB}).Reclaim(); err != nil {
		slog.Warn("reclaim freed pages", "scope", "startup", "err", err)
	}
}

// reconcileBlock runs only when both id lists were read: a short list would delete live history.
func (w *Wired) reconcileBlock() {
	tabs, err := w.Repos.Tabs.IDs()
	if err != nil {
		slog.Warn("list tabs", "scope", "startup", "err", err)
		return
	}
	tasks, err := w.Repos.AdeTasks.IDs()
	if err != nil {
		slog.Warn("list tasks", "scope", "startup", "err", err)
		return
	}
	if _, err := w.blockIn.Life.Reconcile(context.Background(), door.LiveRefs{TabIDs: tabs, TaskIDs: tasks}); err != nil {
		slog.Warn("reconcile the block", "scope", "startup", "err", err)
	}
}

// wireDbServices builds the proof store, starts the block and registers teardown.
func (w *Wired) wireDbServices(opts Options) *proof.Service {
	repositories, emitter := w.Repos, w.Emitter
	proofDeps := proof.Deps{
		Repo: repositories.Proof,
		Emit: func(channel string, payload any) { emitter.Emit(channel, payload) },
	}
	if opts.Clock != nil {
		proofDeps.Now = opts.Clock.Now
	}
	if blobs, err := store.NewBlobs(filepath.Join(config.KiraSpaceHome(), "task-blobs")); err != nil {
		slog.Error("proof: open blob store, proofs are off", "scope", "proof", "err", err)
	} else {
		proofDeps.Blobs = blobs
	}
	proofSvc := proof.New(proofDeps)
	proofTargets := &bridge.ProofWindowTargets{}
	shellForProof := &registryShell{windows: w.Windows}

	w.startBlock(opts)

	w.App = &bridge.AppService{Deps: w.Deps}
	w.ProofStore = proofSvc
	w.Proof = &bridge.ProofService{
		Svc: proofSvc, Dialogs: opts.Dialogs, Windows: repositories.Windows, Events: emitter, Targets: proofTargets,
		Shell: shellForProof, Locations: repositories.Settings, Opener: opts.FileOpener,
		Clipboard: opts.ImageClipboard,
	}
	w.proofShell = shellForProof
	dockerSvc := w.Docker
	w.OnWindowClosing = []func(string){func(key string) {
		docker.CloseWindowBound(dockerSvc.BoundService, key)
	}, proofTargets.Forget}

	w.dbTeardown = func() {
		w.dbSource.Stop()
		w.dbOps.stop()
		if _, err := w.blockIn.Life.Stop(context.Background(), door.Empty{}); err != nil {
			slog.Warn("stop the block", "scope", "shutdown", "err", err)
		}
		docker.StopRestoreBound(dockerSvc.BoundService)
	}
	return proofSvc
}

type registryShell struct {
	windows *shell.WindowRegistry
	open    func(shell.WindowRecord)
}

func (r *registryShell) Keys() []string              { return r.windows.Keys() }
func (r *registryShell) Focus(key string) bool       { return r.windows.Focus(key) }
func (r *registryShell) SetTitle(key, t string) bool { return r.windows.SetTitle(key, t) }
func (r *registryShell) Open(rec shell.WindowRecord) {
	if r.open != nil {
		r.open(rec)
	}
}

func (w *Wired) BindProofShell(open func(shell.WindowRecord)) { w.proofShell.open = open }

func dockerOptions(opts Options, restore docker.RestoreStore) []docker.Option {
	return append([]docker.Option{docker.WithRestoreStore(restore)}, opts.DockerExtra...)
}
