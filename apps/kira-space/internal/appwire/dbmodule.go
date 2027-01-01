package appwire

import (
	"context"
	"log/slog"
	"path/filepath"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/block"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/blockcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/in"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/localauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/proof"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
	"github.com/kirathecat/kira-studio/internal/docker"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/shell"
)

// wireBlock builds the Go block and takes what the rest of the app reads from it; only its build
// fails.
func (w *Wired) wireBlock(opts Options) error {
	w.authorizer = opts.Authorizer
	if w.authorizer == nil {
		w.authorizer = localauth.New(time.Now, localauth.Evaluate, localauth.Available)
	}
	w.execGit = &lateGit{}
	// Before the block, which sends to it.
	w.dbSource = w.newDbSource()
	w.dbSource.Start()
	build := opts.Block
	if build == nil {
		build = w.inProcessBlock(opts)
	}
	surface, err := build(w.blockOut(opts))
	if err != nil {
		return err
	}
	w.blockIn, w.Engine = surface.In, surface.Engine
	local := surface.Local
	if local == nil {
		// Its services are the other process's to answer.
		w.remoteBlock = true
		return nil
	}
	w.Block = local

	w.Connections, w.MaskRules, w.ConnectionConfig = local.Connections, local.MaskRules, local.ConnectionConfig
	w.Tree, w.Console, w.Filters, w.Queries, w.Schema = local.Tree, local.Console, local.Filters, local.Queries, local.Schema
	w.Http, w.Grpc, w.DataGrip = local.Http, local.Grpc, local.DataGrip
	w.Collections, w.Variables, w.VariablesEdit = local.Collections, local.Variables, local.VariablesEdit
	w.Environments, w.ApiConfig = local.Environments, local.ApiConfig
	w.ResponseHistory, w.GrpcHistory = local.ResponseHistory, local.GrpcHistory
	w.DbMcp, w.KeptVars, w.PreparedSvc = local.DbMcp, local.KeptVars, local.PreparedSvc
	return nil
}

// inProcessBlock builds the block over the core's own database.
func (w *Wired) inProcessBlock(opts Options) func(blockcore.Out) (block.Surface, error) {
	return func(out blockcore.Out) (block.Surface, error) {
		return block.New(block.Options{
			DB: opts.DB.DB, Cipher: opts.Cipher, Home: config.KiraSpaceHome(), Port: opts.DbMcpPort, Out: out,
		})
	}
}

func (w *Wired) installer(opts Options) harness.MCPInstaller {
	if opts.McpInstaller != nil {
		return opts.McpInstaller
	}
	return harness.ActiveInstaller(w.Agents)
}

// startBlock builds docker, starts the block and then drops what belongs to tabs and tasks that are
// gone.
func (w *Wired) startBlock(opts Options) {
	deps := w.Deps
	w.Docker = &bridge.DockerService{BoundService: docker.NewBoundService(deps.Events, dockerOptions(opts, deps.Repos.DockerRestore)...)}
	docker.StartRestoreBound(w.Docker.BoundService)
	// The ops tools read live runs, so the server starts after the run service.
	if _, err := w.blockIn.Life.Start(context.Background(), door.LifeStart{Texts: w.promptTexts()}); err != nil {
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
		if _, err := w.blockIn.Life.Stop(context.Background(), door.Empty{}); err != nil {
			slog.Warn("stop the block", "scope", "shutdown", "err", err)
		}
		// The block has sent its last notice.
		w.dbSource.Stop()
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

// SessionGrants is the block's session grants, for flows.
func (w *Wired) SessionGrants() in.Sessions { return w.blockIn.Sessions }
