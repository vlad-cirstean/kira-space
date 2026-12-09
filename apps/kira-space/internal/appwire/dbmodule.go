package appwire

import (
	"errors"
	"log/slog"
	"path/filepath"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/clickhouse"
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/kafka"
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/mariadb"
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/mongo"
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/mysql"
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/postgres"
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/redis"
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/s3"
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/sqlite"
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/sqs"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apifiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/configsync"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbaudit"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/enginecache"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/localauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/maskreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/maskrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/preconnect"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/proof"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/tree"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/docker"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

type dbModule struct {
	router         *adapterhost.Router
	connectionsSvc *connections.Service
	oplogWiring    *oplog.DbSource
	connFiles      *connfiles.Loader
	apiFiles       *apifiles.Store
	apiSecrets     *environments.Secrets
	envFiles       *environments.Store
	envSecrets     *environments.Secrets
	// authorizer is the one reveal gate; connections, variables and kept values share its grace
	// window.
	authorizer *localauth.Authorizer
}

// wireAdapters wires the database module's backbone over the one database; only a settings read
// failure errors.
func (w *Wired) wireAdapters(deps *appcore.Deps, opts Options, opLog *oplog.Log) (*dbModule, error) {
	repositories, db := opts.Repos, opts.DB
	emitter := w.Emitter
	authorizer := opts.Authorizer
	if authorizer == nil {
		authorizer = localauth.New(time.Now, localauth.Evaluate, localauth.Available)
	}

	// Variables and the per-connection correlation key need a Cipher, so they are built apart from
	// repos.New.
	repositories.Variables = repos.NewVariables(db.DB, opts.Cipher)
	repositories.Environments = repos.NewEnvironments(db.DB, opts.Cipher)
	maskKeysRepo := repos.NewMaskKeys(db.DB, opts.Cipher)

	// The connections folder; its callbacks reach the later connections service and run only after
	// Start.
	var connectionsSvc *connections.Service
	var maskRulesSvc *maskrules.Service
	var maskReviewSvc *maskreview.Service
	home := config.KiraSpaceHome()
	connFiles, err := connfiles.New(connfiles.Options{
		DB: db.DB, Dir: configfs.ModuleDir(home, connfiles.Folder),
		Secrets: &connfiles.Secrets{Store: secrets.NewStore(db.DB, opts.Cipher), DB: db.DB},
		OnChange: func(ch connfiles.Changes) {
			connectionsSvc.ConfigChanged(ch)
			bridge.EmitConnectionChanges(emitter, maskRulesSvc, maskReviewSvc, ch)
		},
		OnForget: func(id string) {
			connectionsSvc.Removed(id)
			maskReviewSvc.Forget(id)
		},
	})
	if err != nil {
		return nil, err
	}
	maskRulesSvc = maskrules.New(repositories.MaskRules, maskKeysRepo, connFiles)

	// The SAME authorizer connections.New gets, so reveal grace is shared with variable reveals.
	secretStore := secrets.NewStore(db.DB, opts.Cipher)
	apiSecrets := environments.NewSecrets(secretStore, db.DB, sqlb.SQLite, environments.CollectionSecretOwner)
	envSecrets := environments.NewSecrets(secretStore, db.DB, sqlb.SQLite, environments.SecretOwner)
	// drop at v0.4.0: environments leave the api folder once, before either folder loads.
	if err := environments.MoveFromAPI(environments.MoveOptions{
		DB:     db.DB,
		APIDir: configfs.ModuleDir(home, apifiles.Folder), EnvDir: configfs.ModuleDir(home, environments.Folder),
		SyncDir: filepath.Join(configfs.Root(home), configsync.DirName),
	}); err != nil {
		return nil, err
	}
	apiFiles, err := apifiles.New(apifiles.Options{
		DB: db.DB, Dir: configfs.ModuleDir(home, apifiles.Folder), Secrets: apiSecrets,
		OnChange: func(ch apifiles.Changes) { bridge.EmitApiChanges(emitter, ch) },
	})
	if err != nil {
		return nil, err
	}
	envFiles, err := environments.New(environments.Options{
		DB: db.DB, Dir: configfs.ModuleDir(home, environments.Folder), Secrets: envSecrets,
		OnChange: func(ch environments.Changes) { bridge.EmitEnvironmentChanges(emitter, ch) },
	})
	if err != nil {
		return nil, err
	}
	deps.DB = db.DB
	deps.StartedAt = time.Now().UnixMilli()
	deps.Environments = environments.NewService(repositories.Environments, repositories.Variables, authorizer, envSecrets, apiSecrets)
	deps.Environments.UseBindings(func(collectionID string) (environments.Binding, bool, error) {
		b, err := apiFiles.Binding(collectionID)
		if errors.Is(err, apifiles.ErrNotFound) {
			return environments.BindingOff, false, nil
		}
		return b, err == nil, err
	})
	deps.MaskRules = maskRulesSvc
	deps.ConnectionFiles = connFiles

	// Read from the just-migrated settings row; the cache budget needs it.
	settings, err := repositories.Settings.GetAll()
	if err != nil {
		return nil, err
	}
	adapterDeps := adapters.Deps{Log: func(level, message string) {
		switch level {
		case "error":
			slog.Error("adapter log", "scope", "adapter", "detail", message)
		case "warn":
			slog.Warn("adapter log", "scope", "adapter", "detail", message)
		default:
			slog.Info("adapter log", "scope", "adapter", "detail", message)
		}
	}}
	goCache := enginecache.NewCache(settings.Cache.L2BudgetMb*1024*1024, adapterDeps.Log)
	router := adapterhost.NewRouter(adapterDeps, goCache)
	deps.Router = router

	preconnectSupervisor := preconnect.New()
	connectionsSvc = connections.New(connections.Deps{
		Conns: repositories.Connections, Files: connFiles, Metadata: repositories.Metadata,
		Auth: authorizer, Backend: router, Preconnect: preconnectSupervisor,
	})
	connectionsSvc.Start()
	deps.Connections = connectionsSvc
	deps.Tree = tree.New(repositories.Connections, repositories.Metadata, router, connectionsSvc)

	router.PushCacheConfig(settings)

	// The router's in-process scheduler is the database ops' only event source.
	oplogWiring := oplog.NewDbSource(router.Host(), opLog, repositories.OpLog.PruneCategory,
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
	oplogWiring.Start()

	// A scratch tab's response history is swept once per launch; tabs is the liveness oracle.
	if err := repositories.ResponseHistory.SweepOrphans(); err != nil {
		slog.Warn("sweep orphaned response history", "scope", "startup", "err", err)
	}
	if err := repositories.GrpcHistory.SweepOrphans(); err != nil {
		slog.Warn("sweep orphaned grpc call history", "scope", "startup", "err", err)
	}
	// Return freed pages once the freelist is worth reclaiming; no-op while auto_vacuum is NONE.
	if err := (&repos.Maintenance{DB: db.DB}).Reclaim(); err != nil {
		slog.Warn("reclaim freed pages", "scope", "startup", "err", err)
	}

	// Column review needs the router, so the connections folder's callbacks reach it through the
	// variable after connFiles.Start.
	maskReviewSvc = maskreview.New(maskreview.Deps{
		Conns: repositories.Connections, States: connectionsSvc, Tree: deps.Tree, Rules: maskRulesSvc,
		Reviewed: repositories.MaskReview, Prompts: w.Prompts,
	})
	deps.MaskReview = maskReviewSvc
	connectionsSvc.OnMetadataInvalidated(maskReviewSvc.Connected)
	connectionsSvc.OnStateChange(func(st model.ConnectionState) {
		if st.Status == "disconnected" || st.Status == "error" {
			maskReviewSvc.Forget(st.ConnectionID)
		}
	})

	return &dbModule{
		router: router, connectionsSvc: connectionsSvc, oplogWiring: oplogWiring,
		connFiles: connFiles, apiFiles: apiFiles, apiSecrets: apiSecrets, envFiles: envFiles, envSecrets: envSecrets, authorizer: authorizer,
	}, nil
}

type dbEmbedded struct {
	dbMcpSvc      *bridge.DbMcpService
	dbMcpSessions *dbmcp.SessionPool
	dockerSvc     *bridge.DockerService
	eventsDetach  func()
}

// wireEmbedded wires DB MCP (with its approval broker) and Docker; process-wide singletons come
// from w.
func (w *Wired) wireEmbedded(deps appcore.Deps, installer harness.MCPInstaller, connectionsSvc *connections.Service, oplogWiring *oplog.DbSource, proofSvc *proof.Service, agentAPI *agentapi.Service, opts Options) dbEmbedded {
	// The approval broker is built here so its subscription survives a server restart; a
	// StartIfEnabled failure is logged, never fatal.
	dbMcpApprovals := dbmcp.NewApprovalBroker(time.Now, w.Approvals)
	dbMcpSvc := bridge.NewDbMcpService(deps, installer, dbMcpApprovals)
	dbMcpSvc.Port = opts.DbMcpPort
	dbMcpSvc.Prepared = w.Prepared
	dbMcpSvc.SessionAudit = w.dbAudit
	dbMcpApprovals.SetObserver(w.dbAudit)
	dbMcpSessions := bridge.NewDbMcpSessions(dbMcpSvc)
	dbMcpSessions.Store = w.Repos.RunnerGrants
	dbMcpSessions.OnEnd = func(sessionID string) { w.Kept.ClearScope(dbmcp.KeptScopeOf(sessionID)) }

	// The ops tools read live runs, so the server starts after the run service.
	dbMcpSvc.Runs = bridge.NewScriptRunControl(w.runs)
	dbMcpSvc.Scripts = bridge.NewScriptControl(w.runs)
	dbMcpSvc.API = agentAPI
	dbMcpSvc.ExecEnv = execcmd.EnvOf(opts.UserEnv)
	w.execGit = &dbmcp.LateGit{}
	dbMcpSvc.ExecGit = w.execGit
	dbMcpSvc.OpLog = w.Git.opLog
	dbMcpSvc.Kept = w.Kept
	bridge.StartDbMcpIfEnabled(dbMcpSvc)
	dockerSvc := &bridge.DockerService{BoundService: docker.NewBoundService(deps.Events, dockerOptions(opts, deps.Repos.DockerRestore)...)}
	docker.StartRestoreBound(dockerSvc.BoundService)
	dbMcpSvc.ExecDockerContexts = dockerSvc.BoundService.Contexts
	eventsDetach := w.Events.AttachDb(bridge.DbSources{Connections: connectionsSvc})

	return dbEmbedded{
		dbMcpSvc: dbMcpSvc, dbMcpSessions: dbMcpSessions,
		dockerSvc: dockerSvc, eventsDetach: eventsDetach,
	}
}

// wireDbServices builds the proof store, embedded services and bound services, starts config
// folders and registers teardown.
func (w *Wired) wireDbServices(dbm *dbModule, opts Options) (*proof.Service, *dbmcp.SessionPool) {
	deps, repositories, emitter := w.Deps, w.Repos, w.Emitter
	if err := repositories.DbAudit.ReconcileRunning("app exited"); err != nil {
		slog.Warn("db audit: reconcile", "scope", "startup", "err", err)
	}
	w.dbAudit = dbaudit.New(dbaudit.Deps{
		Store: repositories.DbAudit, Redactor: dbm.router,
		ConnName: func(id string) string {
			if c, err := repositories.Connections.Get(id); err == nil && c != nil {
				return c.Name
			}
			return ""
		},
		Emit: func(taskID string) { emitter.Emit(adewire.ChannelDbAudit, adewire.DbAuditEvent{TaskID: taskID}) },
	})
	proofDeps := proof.Deps{
		Repo: repositories.Proof, Approvals: w.Approvals,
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
	proofSvc.RaisePendingReviews()
	proofTargets := &bridge.ProofWindowTargets{}
	shellForProof := &registryShell{windows: w.Windows}

	installer := opts.McpInstaller
	if installer == nil {
		installer = harness.ActiveInstaller(w.Agents)
	}
	w.Kept = keptvars.New(keptvars.Options{
		Retention: bridge.KeptRetention(repositories.Settings),
		OnChange:  func(rev uint64) { emitter.Emit(bridge.ChannelKeptChanged, bridge.KeptChanged{Revision: rev}) },
	})
	w.KeptVars = &bridge.KeptVarsService{Store: w.Kept, Settings: repositories.Settings, Auth: dbm.authorizer, TaskTitle: func(id string) string {
		if t, err := repositories.AdeTasks.GetTask(id); err == nil {
			return t.Title
		}
		return ""
	}}
	agentAPI := &agentapi.Service{Kept: w.Kept, Envs: dbm.envFiles, Secrets: dbm.envSecrets, Ops: dbm.router.Host(), Globals: bridge.AgentAPIGlobals(repositories.Settings), Access: bridge.AgentAPIAccess(repositories.Settings)}
	embedded := w.wireEmbedded(deps, installer, dbm.connectionsSvc, dbm.oplogWiring, proofSvc, agentAPI, opts)
	w.KeptVars.Staged = embedded.dbMcpSvc.Approvals
	dbm.apiFiles.Start()
	dbm.envFiles.Start()
	dbm.connFiles.Start()

	w.Router = dbm.router
	w.App = &bridge.AppService{Deps: deps}
	w.Connections = &bridge.ConnectionsService{Deps: deps}
	w.MaskRules = &bridge.MaskRulesService{Deps: deps}
	w.ConnectionConfig = &bridge.ConnectionConfigService{Deps: deps, Files: dbm.connFiles}
	w.ConnectionFiles = dbm.connFiles
	w.Tree = &bridge.TreeService{Deps: deps}
	w.Console = &bridge.ConsoleService{Deps: deps}
	w.Filters = &bridge.FiltersService{Deps: deps}
	w.Queries = &bridge.QueriesService{Deps: deps}
	w.Schema = &bridge.SchemaService{Deps: deps}
	w.Http = &bridge.HttpService{Deps: deps}
	w.Grpc = &bridge.GrpcService{Deps: deps}
	w.Collections = &bridge.CollectionsService{Deps: deps, Files: dbm.apiFiles, Env: dbm.envFiles}
	w.Variables = &bridge.VariablesService{Deps: deps}
	w.VariablesEdit = &bridge.VariablesEditService{Deps: deps, Files: dbm.apiFiles, Env: dbm.envFiles, Auth: dbm.authorizer}
	w.Environments = &bridge.EnvironmentsService{Deps: deps, Files: dbm.envFiles, Agent: agentAPI}
	w.ApiConfig = &bridge.ApiConfigService{Deps: deps, Files: dbm.apiFiles, Env: dbm.envFiles}
	w.ApiFiles = dbm.apiFiles
	w.EnvFiles = dbm.envFiles
	w.ResponseHistory = &bridge.ResponseHistoryService{Deps: deps}
	w.GrpcHistory = &bridge.GrpcHistoryService{Deps: deps}
	w.DataGrip = &bridge.DataGripService{Deps: deps}
	w.DbMcp = embedded.dbMcpSvc
	w.DbMcpSessions = embedded.dbMcpSessions
	w.Docker = embedded.dockerSvc
	w.ProofStore = proofSvc
	w.Proof = &bridge.ProofService{
		Svc: proofSvc, Dialogs: opts.Dialogs, Windows: repositories.Windows, Events: emitter, Targets: proofTargets,
		Shell: shellForProof, Locations: repositories.Settings, Opener: opts.FileOpener,
		Clipboard: opts.ImageClipboard,
	}
	w.proofShell = shellForProof
	w.OnWindowClosing = []func(string){func(key string) {
		docker.CloseWindowBound(embedded.dockerSvc.BoundService, key)
	}, proofTargets.Forget}

	w.dbTeardown = func() {
		embedded.eventsDetach()
		dbm.oplogWiring.Stop()
		// DB MCP stops before connectionsSvc.Shutdown(): stopFn abandons parked approvals and
		// drains, so no run_query dials a preconnect target during teardown.
		embedded.dbMcpSessions.Close()
		bridge.StopDbMcp(embedded.dbMcpSvc)
		w.Kept.Close()
		dbm.connectionsSvc.Shutdown()
		docker.StopRestoreBound(embedded.dockerSvc.BoundService)
		dbm.apiFiles.Close()
		dbm.envFiles.Close()
		dbm.connFiles.Close()
	}
	return proofSvc, embedded.dbMcpSessions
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
