// Package block builds the Go block, the database tools and the API client, from the core's doors,
// one database, a cipher and a home.
package block

import (
	"context"
	"database/sql"
	"errors"
	"log/slog"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/clickhouse" // registers the engine
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/kafka"      // registers the engine
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/mariadb"    // registers the engine
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/mongo"      // registers the engine
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/mysql"      // registers the engine
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/postgres"   // registers the engine
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/redis"      // registers the engine
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/s3"         // registers the engine
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/sqlite"     // registers the engine
	_ "github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters/sqs"        // registers the engine
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/apifiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/blockcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connections"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/connfiles"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbaudit"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/enginecache"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/environments"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/keptvars"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/localauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/maskreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/maskrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/preconnect"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/prepared"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/tree"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/configfs"
	"github.com/kirathecat/kira-studio/internal/docker"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/prompts"
	"github.com/kirathecat/kira-studio/internal/secrets"
	"github.com/kirathecat/kira-studio/internal/sqlb"
)

// Options is what a block is built from.
type Options struct {
	DB     *sql.DB
	Cipher *secrets.Cipher
	Home   string
	// Port is the database MCP server's; zero keeps the default.
	Port int
	// Out are the block's calls into the core, the emitter included.
	Out blockcore.Out
	Old Old
}

// Old is what packages of the block still take from a core in the same process.
type Old struct {
	Deps       appcore.Deps
	Authorizer *localauth.Authorizer
	Prompts    *prompts.Router
	Approvals  *approvals.Queue
	OpLog      *oplog.Log
	Installer  harness.MCPInstaller
	UserEnv    *loginshell.UserEnv
	ExecGit    *dbmcp.LateGit
	// DockerContexts lists the docker contexts exec may name; nil until docker is built.
	DockerContexts func() ([]docker.ContextInfo, error)
	// AuditChanged tells the windows that a task's database audit trail changed.
	AuditChanged func(taskID string)
}

// Block is a block of this process. Test support reaches limits, caps and grants through it.
type Block struct {
	deps    blockcore.Deps
	oldDeps appcore.Deps
	surface Surface

	DbMcpSessions *dbmcp.SessionPool
	Kept          *keptvars.Store
	Prepared      *prepared.Store
	ApiFiles      *apifiles.Store
	EnvFiles      *environments.Store

	Connections      *bridge.ConnectionsService
	MaskRules        *bridge.MaskRulesService
	ConnectionConfig *bridge.ConnectionConfigService
	Tree             *bridge.TreeService
	Console          *bridge.ConsoleService
	Filters          *bridge.FiltersService
	Queries          *bridge.QueriesService
	Schema           *bridge.SchemaService
	Http             *bridge.HttpService
	Grpc             *bridge.GrpcService
	Collections      *bridge.CollectionsService
	Variables        *bridge.VariablesService
	VariablesEdit    *bridge.VariablesEditService
	Environments     *bridge.EnvironmentsService
	ApiConfig        *bridge.ApiConfigService
	ResponseHistory  *bridge.ResponseHistoryService
	GrpcHistory      *bridge.GrpcHistoryService
	DataGrip         *bridge.DataGripService
	DbMcp            *bridge.DbMcpService
	KeptVars         *bridge.KeptVarsService
	PreparedSvc      *bridge.PreparedService

	audit *dbaudit.Recorder

	mu       sync.Mutex
	started  bool
	releases map[string]func()
	detach   func()
	stopOnce func()
}

// Surface is what a core holds of a block, in this process or another.
type Surface struct {
	In In
	// Services are the bound services.
	Services []any
	// Engine serves one renderer stream of the data engine; strict refuses unknown request fields.
	Engine func(conn bridge.StreamSession, strict bool)
	// Local is nil for a block in another process.
	Local *Block
}

// Deps is the core's Deps with the block's services filled in.
func (b *Block) Deps() appcore.Deps { return b.oldDeps }

// Router is the block's engine router.
func (b *Block) Router() *adapterhost.Router { return b.deps.Router }

// BindScripts gives the MCP server the script runs, which are built after the block. Call it before
// Life.Start.
func (b *Block) BindScripts(runs dbmcp.ScriptRunControl, scripts dbmcp.ScriptControl) {
	b.DbMcp.Runs, b.DbMcp.Scripts = runs, scripts
}

// New builds the block; nothing listens or watches until Life.Start. Only a settings read and a
// folder's static setup fail.
func New(o Options) (Surface, error) {
	old := o.Old
	deps := old.Deps
	emitter := o.Out.Events
	repositories := deps.Repos
	own := repos.NewBlockRepos(o.DB, o.Cipher)
	// The bridge services read the block's tables through the core's aggregate.
	repositories.Variables, repositories.Environments = own.Variables, own.Environments

	b := &Block{releases: map[string]func(){}}

	// The connections folder's callbacks reach the later services and run only after Start.
	var connectionsSvc *connections.Service
	var maskRulesSvc *maskrules.Service
	var maskReviewSvc *maskreview.Service
	connFiles, err := connfiles.New(connfiles.Options{
		DB: o.DB, Dir: configfs.ModuleDir(o.Home, connfiles.Folder),
		Secrets: &connfiles.Secrets{Store: secrets.NewStore(o.DB, o.Cipher), DB: o.DB},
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
		return Surface{}, err
	}
	maskRulesSvc = maskrules.New(own.MaskRules, own.MaskKeys, connFiles)

	// The SAME authorizer connections.New gets, so reveal grace is shared with variable reveals.
	secretStore := secrets.NewStore(o.DB, o.Cipher)
	apiSecrets := environments.NewSecrets(secretStore, o.DB, sqlb.SQLite, environments.CollectionSecretOwner)
	envSecrets := environments.NewSecrets(secretStore, o.DB, sqlb.SQLite, environments.SecretOwner)
	apiFiles, err := apifiles.New(apifiles.Options{
		DB: o.DB, Dir: configfs.ModuleDir(o.Home, apifiles.Folder), Secrets: apiSecrets,
		OnChange: func(ch apifiles.Changes) { bridge.EmitApiChanges(emitter, ch) },
	})
	if err != nil {
		return Surface{}, err
	}
	envFiles, err := environments.New(environments.Options{
		DB: o.DB, Dir: configfs.ModuleDir(o.Home, environments.Folder), Secrets: envSecrets,
		OnChange: func(ch environments.Changes) { bridge.EmitEnvironmentChanges(emitter, ch) },
	})
	if err != nil {
		return Surface{}, err
	}
	envs := environments.NewService(own.Environments, own.Variables, old.Authorizer, envSecrets, apiSecrets)
	envs.UseBindings(func(collectionID string) (environments.Binding, bool, error) {
		binding, err := apiFiles.Binding(collectionID)
		if errors.Is(err, apifiles.ErrNotFound) {
			return environments.BindingOff, false, nil
		}
		return binding, err == nil, err
	})

	// The cache budget needs it.
	settings, err := o.Out.Settings.Get(context.Background(), door.Empty{})
	if err != nil {
		return Surface{}, err
	}
	adapterDeps := adapters.Deps{Log: adapterLog}
	router := adapterhost.NewRouter(adapterDeps, enginecache.NewCache(settings.CacheBudgetMb*1024*1024, adapterDeps.Log))

	connectionsSvc = connections.New(connections.Deps{
		Conns: own.Connections, Files: connFiles, Metadata: own.Metadata,
		Auth: old.Authorizer, Backend: router, Preconnect: preconnect.New(), Prompts: old.Prompts,
	})
	connectionsSvc.Start()
	treeSvc := tree.New(own.Connections, own.Metadata, router, connectionsSvc)
	router.ConfigureCache(settings.CacheBudgetMb)

	// Column review needs the router, so the connections folder's callbacks reach it through the
	// variable after connFiles.Start.
	maskReviewSvc = maskreview.New(maskreview.Deps{
		Conns: own.Connections, States: connectionsSvc, Tree: treeSvc, Rules: maskRulesSvc,
		Reviewed: own.MaskReview, Prompts: old.Prompts,
	})
	connectionsSvc.OnMetadataInvalidated(maskReviewSvc.Connected)
	connectionsSvc.OnStateChange(func(st model.ConnectionState) {
		if st.Status == "disconnected" || st.Status == "error" {
			maskReviewSvc.Forget(st.ConnectionID)
		}
	})

	deps.DB, deps.StartedAt = o.DB, time.Now().UnixMilli()
	deps.Environments, deps.MaskRules, deps.MaskReview = envs, maskRulesSvc, maskReviewSvc
	deps.Connections, deps.ConnectionFiles, deps.Tree, deps.Router = connectionsSvc, connFiles, treeSvc, router
	b.oldDeps = deps
	b.deps = blockcore.Deps{
		DB: o.DB, Home: o.Home, Repos: own, Out: o.Out, Prompts: deps.Prompts,
		Connections: connectionsSvc, ConnectionFiles: connFiles, Tree: treeSvc, Router: router,
		Environments: envs, MaskRules: maskRulesSvc, MaskReview: maskReviewSvc,
	}
	b.ApiFiles, b.EnvFiles = apiFiles, envFiles

	b.audit = dbaudit.New(dbaudit.Deps{
		Store: own.DbAudit, Redactor: router,
		ConnName: func(id string) string {
			if c, err := own.Connections.Get(id); err == nil && c != nil {
				return c.Name
			}
			return ""
		},
		Emit: old.AuditChanged,
	})
	b.buildAgentTools(o, envSecrets)
	b.buildServices(old.Authorizer, connFiles)

	stopOps := forwardOps(router.Host(), own.Connections, o.Out.DbOps)
	b.stopOnce = sync.OnceFunc(func() {
		// First, so the ops the shutdown cancels are settled as left running.
		stopOps()
		if b.detach != nil {
			b.detach()
		}
		// DB MCP stops before connectionsSvc.Shutdown(): stopFn abandons parked approvals and
		// drains, so no run_query dials a preconnect target during teardown.
		b.DbMcpSessions.Close()
		bridge.StopDbMcp(b.DbMcp)
		b.Kept.Close()
		connectionsSvc.Shutdown()
		apiFiles.Close()
		envFiles.Close()
		connFiles.Close()
	})
	b.surface = b.newSurface()
	return b.surface, nil
}

func adapterLog(level, message string) {
	switch level {
	case "error":
		slog.Error("adapter log", "scope", "adapter", "detail", message)
	case "warn":
		slog.Warn("adapter log", "scope", "adapter", "detail", message)
	default:
		slog.Info("adapter log", "scope", "adapter", "detail", message)
	}
}

// buildAgentTools builds what agents reach: prepared requests, kept values and the MCP server with
// its session pool.
func (b *Block) buildAgentTools(o Options, envSecrets *environments.Secrets) {
	old := o.Old
	repositories := old.Deps.Repos
	emitter := o.Out.Events
	b.Prepared = prepared.New(old.Prompts)
	b.Kept = keptvars.New(keptvars.Options{
		Retention: bridge.KeptRetention(repositories.Settings),
		OnChange:  func(rev uint64) { emitter.Emit(bridge.ChannelKeptChanged, bridge.KeptChanged{Revision: rev}) },
	})
	agentAPI := &agentapi.Service{
		Kept: b.Kept, Envs: b.EnvFiles, Secrets: envSecrets, Ops: b.deps.Router.Host(),
		Globals: bridge.AgentAPIGlobals(repositories.Settings), Access: bridge.AgentAPIAccess(repositories.Settings),
	}
	b.Environments = &bridge.EnvironmentsService{Deps: b.oldDeps, Files: b.EnvFiles, Agent: agentAPI}

	// The approval broker is built here so its subscription survives a server restart.
	broker := dbmcp.NewApprovalBroker(time.Now, old.Approvals)
	svc := bridge.NewDbMcpService(b.oldDeps, old.Installer, broker)
	svc.Port = o.Port
	svc.Prepared = b.Prepared
	svc.SessionAudit = b.audit
	broker.SetObserver(b.audit)
	svc.API = agentAPI
	svc.ExecEnv = execcmd.EnvOf(old.UserEnv)
	svc.ExecGit = old.ExecGit
	svc.OpLog = old.OpLog
	svc.Kept = b.Kept
	svc.ExecDockerContexts = old.DockerContexts
	b.DbMcp = svc

	sessions := bridge.NewDbMcpSessions(svc)
	sessions.Store = b.deps.Repos.RunnerGrants
	sessions.OnEnd = func(sessionID string) { b.Kept.ClearScope(dbmcp.KeptScopeOf(sessionID)) }
	b.DbMcpSessions = sessions
}

// buildServices builds the bound services over deps.
func (b *Block) buildServices(auth *localauth.Authorizer, connFiles *connfiles.Loader) {
	deps, apiFiles, envFiles := b.oldDeps, b.ApiFiles, b.EnvFiles
	o := b.deps.Out
	b.Connections = &bridge.ConnectionsService{Deps: deps}
	b.MaskRules = &bridge.MaskRulesService{Deps: deps}
	b.ConnectionConfig = &bridge.ConnectionConfigService{Deps: deps, Files: connFiles}
	b.Tree = &bridge.TreeService{Deps: deps}
	b.Console = &bridge.ConsoleService{Deps: deps}
	b.Filters = &bridge.FiltersService{Deps: deps}
	b.Queries = &bridge.QueriesService{Deps: deps}
	b.Schema = &bridge.SchemaService{Deps: deps}
	b.Http = &bridge.HttpService{Deps: deps}
	b.Grpc = &bridge.GrpcService{Deps: deps}
	b.Collections = &bridge.CollectionsService{Deps: deps, Files: apiFiles, Env: envFiles}
	b.Variables = &bridge.VariablesService{Deps: deps}
	b.VariablesEdit = &bridge.VariablesEditService{Deps: deps, Files: apiFiles, Env: envFiles, Auth: auth}
	b.ApiConfig = &bridge.ApiConfigService{Deps: deps, Files: apiFiles, Env: envFiles}
	b.ResponseHistory = &bridge.ResponseHistoryService{Deps: deps}
	b.GrpcHistory = &bridge.GrpcHistoryService{Deps: deps}
	b.DataGrip = &bridge.DataGripService{Deps: deps}
	b.KeptVars = &bridge.KeptVarsService{
		Store: b.Kept, Settings: deps.Repos.Settings, Auth: auth, Staged: b.DbMcp.Approvals,
		TaskTitle: func(id string) string {
			t, err := o.Tasks.Title(context.Background(), door.TaskRef{TaskID: id})
			if err != nil {
				return ""
			}
			return t.Title
		},
	}
	b.PreparedSvc = &bridge.PreparedService{Store: b.Prepared}
}

func (b *Block) serveEngine(conn bridge.StreamSession, strict bool) {
	bridge.ServeEngineStream(b.Router(), conn, strict)
}
