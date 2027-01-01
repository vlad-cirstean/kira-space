package bridge

import (
	"context"
	"github.com/kirathecat/kira-studio/internal/docker"
	"github.com/kirathecat/kira-studio/internal/embedded"
	"log/slog"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mcpauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

const dbMcpServerName = "kira-studio"

// dbMcpTokenName is the token file name: one instance runs per app process and Space home, so no
// repo-id slug.
const dbMcpTokenName = "mcp-db"

// DbMcpService is the Database MCP section's surface; it owns the embedded server's start and stop.
type DbMcpService struct {
	Deps      appcore.Deps
	Installer harness.MCPInstaller
	// Approvals is the prompt-mode broker, built once by app wiring so it outlives server restarts.
	Approvals *dbmcp.ApprovalBroker
	// ExecEnv is the PATH and kubeconfig exec runs kubectl with; nil leaves exec unregistered.
	ExecEnv func() execcmd.Env
	// ExecDockerContexts lists the docker contexts exec may name; nil skips the check. Read lazily:
	// docker is built after the server starts.
	ExecDockerContexts func() ([]docker.ContextInfo, error)
	// ExecTimeCapScale, when set, multiplies exec's time caps if above zero (flow tests). Read in
	// each exec call.
	ExecTimeCapScale func() float64
	// Execs records exec runs in the core's operation log; nil leaves exec unregistered.
	Execs *ExecRuns
	// Git runs git for task sessions; nil leaves git out.
	Git dbmcp.GitExec
	// Runs backs the script-run half of the operations tools.
	Runs dbmcp.ScriptRunControl
	// Scripts backs the script tools.
	Scripts dbmcp.ScriptControl
	// API backs exec's curl; nil leaves curl out.
	API dbmcp.APIRequester
	// Kept backs list (what: temp) and the approval wait on kept values; nil leaves them off.
	Kept dbmcp.KeptStore
	// Prepared takes what the prepare tool hands the user; nil leaves the tool out.
	Prepared dbmcp.PreparedSink
	// Limits are extra run_query limits (flow tests); production adds its own in dbmcp.
	Limits []dbmcp.Limit
	// Port overrides dbmcp.DefaultPort (flow tests); zero keeps the default.
	Port int
	// SessionAudit records the session server's tool calls; the external server never audits.
	SessionAudit dbmcp.Auditor

	embedded embedded.Service[*dbmcp.Server, DbMcpStatus]
}

func NewDbMcpService(deps appcore.Deps, installer harness.MCPInstaller, approvals *dbmcp.ApprovalBroker) *DbMcpService {
	s := &DbMcpService{Deps: deps, Installer: installer, Approvals: approvals}
	s.embedded = embedded.Service[*dbmcp.Server, DbMcpStatus]{
		StartFn: func(mint bool) (*dbmcp.Server, error) {
			home := config.KiraSpaceHome()
			// The helper script depends only on the token file's path, so ensure it once per start.
			if _, err := mcpauth.EnsureHeaderHelperScript(home, mcpauth.HelperTokenPathNamed(home, dbMcpTokenName)); err != nil {
				return nil, err
			}
			cfg := s.serverConfig(s.Port)
			cfg.Token = dbMcpTokenProviderFor(home, mint)
			srv, err := dbmcp.New(cfg)
			if err != nil {
				return nil, err
			}
			go func() {
				if err := srv.Serve(); err != nil {
					slog.Warn("db mcp embedded server", "scope", "dbmcp", "err", err)
				}
			}()
			return srv, nil
		},
		// Approvals stays usable for a re-enable. Abandon runs before Close: a run_query handler
		// parked in Request would block Shutdown until the backstop.
		StopFn: func(srv *dbmcp.Server) {
			s.Approvals.AbandonExternal()
			_ = srv.Close()
		},
		StatusFn: func(srv *dbmcp.Server, startErr error) DbMcpStatus {
			inst := s.Installer.Status()
			st := DbMcpStatus{AgentAvailable: inst.Path != "", Probed: inst.Probed}
			if srv == nil {
				if startErr != nil {
					st.Error = startErr.Error()
				}
				return st
			}
			st.Running = true
			// Command is "" when the helper token mirror is missing or fails to verify against the
			// record.
			if helperTokenValid(srv) {
				helperPath := mcpauth.HeaderHelperScriptPath(config.KiraSpaceHome())
				st.Command = s.Installer.Command(dbMcpServerName, srv.URL(), helperPath)
			}
			if exp := srv.TokenExpiry(); !exp.IsZero() {
				st.ExpiresAt = exp.Format(time.RFC3339)
			}
			return st
		},
	}
	return s
}

// serverConfig is shared by both instances; the external adds Token, the session pool Sessions.
func (s *DbMcpService) serverConfig(port int) dbmcp.Config {
	return dbmcp.Config{
		Home:             config.KiraSpaceHome(),
		Conns:            s.Deps.Connections,
		Tree:             s.Deps.Tree,
		Query:            s.Deps.Router,
		Approvals:        s.Approvals,
		Ops:              s.Deps.Router,
		ExecOps:          s.execOps(),
		Runs:             s.Runs,
		Scripts:          s.Scripts,
		API:              s.API,
		Kept:             s.Kept,
		MaskRules:        s.Deps.MaskRules,
		ColumnReview:     s.Deps.MaskReview,
		ExplainThreshold: s.explainThreshold,
		PreviewResponses: s.previewResponses,
		Exec:             s.execConfig(),
		Prepared:         s.Prepared,
		Logger:           slog.Default(),
		Prompts:          s.Deps.Prompts,
		Limits:           s.Limits,
		Port:             port,
	}
}

// execOps keeps a nil ExecRuns from reading as a set interface.
func (s *DbMcpService) execOps() dbmcp.ExecOpsControl {
	if s.Execs == nil {
		return nil
	}
	return s.Execs
}

// NewDbMcpSessions returns the pool for db_mcp steps; a package func, as a bound method would
// hand tokens to the renderer.
func NewDbMcpSessions(s *DbMcpService) *dbmcp.SessionPool {
	return dbmcp.NewSessionPool(s.Approvals, func(*dbmcp.SessionTokens) dbmcp.Config {
		cfg := s.serverConfig(dbmcp.EphemeralPort)
		cfg.Audit = s.SessionAudit
		return cfg
	})
}

// DbMcpStatus is the wire projection every method below returns.
type DbMcpStatus struct {
	Running        bool     `json:"running"`
	Command        string   `json:"command"`
	AgentAvailable bool     `json:"agentAvailable"`
	Probed         []string `json:"probed"`
	// ExpiresAt is the token's RFC 3339 expiry; "" when nothing runs or it is unstamped.
	ExpiresAt string `json:"expiresAt"`
	// Error names why Running is false despite the setting on (a bind failure).
	Error string `json:"error"`
}

func (s *DbMcpService) Status() DbMcpStatus {
	return s.embedded.Status()
}

// dbMcpTokenProviderFor implements dbmcp.TokenProvider: mint always persists a fresh token
// (explicit enable); otherwise load, minting only if none exists or it lapsed (boot).
func dbMcpTokenProviderFor(home string, mint bool) dbmcp.TokenProvider {
	return func() (mcpauth.Record, string, bool, error) {
		path := mcpauth.PathNamed(home, dbMcpTokenName)
		helperPath := mcpauth.HelperTokenPathNamed(home, dbMcpTokenName)
		if mint {
			return remintDbMcpToken(path, helperPath)
		}
		plain, rec, minted, err := mcpauth.LoadOrMintTTL(path, mcpauth.TTL)
		if err != nil {
			return rec, plain, minted, err
		}
		if minted {
			if serr := mcpauth.SaveHelperToken(helperPath, plain); serr != nil {
				return rec, plain, minted, serr
			}
			return rec, plain, minted, nil
		}
		// A loaded record must still have a verifying helper mirror, or clients stay on 401: a
		// plaintext cannot be re-derived from a hash.
		if helperTokenMatchesRecord(helperPath, rec) {
			return rec, plain, minted, nil
		}
		return remintDbMcpToken(path, helperPath)
	}
}

// remintDbMcpToken persists the record (hash+salt) and the helper mirror (plaintext) together:
// neither recovers the other.
func remintDbMcpToken(path, helperPath string) (mcpauth.Record, string, bool, error) {
	plain, rec, err := mcpauth.MintTTL(mcpauth.TTL)
	if err != nil {
		return mcpauth.Record{}, "", false, err
	}
	if err := mcpauth.Save(path, rec); err != nil {
		return mcpauth.Record{}, "", false, err
	}
	if err := mcpauth.SaveHelperToken(helperPath, plain); err != nil {
		return mcpauth.Record{}, "", false, err
	}
	return rec, plain, true, nil
}

func helperTokenMatchesRecord(helperPath string, rec mcpauth.Record) bool {
	plain, ok, err := mcpauth.LoadHelperToken(helperPath)
	if err != nil || !ok {
		return false
	}
	return mcpauth.Verify(plain, rec)
}

// helperTokenValid gates Command/Install on the mirror verifying against the record the server
// checks.
func helperTokenValid(srv *dbmcp.Server) bool {
	helperPath := mcpauth.HelperTokenPathNamed(config.KiraSpaceHome(), dbMcpTokenName)
	return helperTokenMatchesRecord(helperPath, srv.TokenRecord())
}

// explainThreshold reads dbmcp.Config.ExplainThreshold fresh each call, as a stale one would
// mis-flag queries; a read failure uses the default and logs once.
func (s *DbMcpService) explainThreshold() int {
	settings, err := s.Deps.Repos.Settings.GetAll()
	if err != nil {
		slog.Warn("db mcp: read expensive-query threshold, using default", "scope", "dbmcp", "err", err)
		return model.DefaultSettings().Advanced.ExpensiveQueryRows
	}
	return settings.Advanced.ExpensiveQueryRows
}

// previewResponses reads dbmcp.Config.PreviewResponses fresh each call; a read failure fails closed
// (true), as unreviewed data is the unsafe direction.
func (s *DbMcpService) previewResponses() bool {
	settings, err := s.Deps.Repos.Settings.GetAll()
	if err != nil {
		slog.Warn("db mcp: read preview setting, holding results for review", "scope", "dbmcp", "err", err)
		return true
	}
	return settings.DbMcp.PreviewResponses
}

// execTool reads dbmcp.ExecConfig.Enabled fresh each call; a read failure fails closed: the tool is
// not listed.
func (s *DbMcpService) execTool() bool {
	settings, err := s.Deps.Repos.Settings.GetAll()
	if err != nil {
		slog.Warn("db mcp: read exec setting, turning exec off", "scope", "dbmcp", "err", err)
		return false
	}
	return settings.DbMcp.ExecTool
}

// execUnknown is dbmcp.ExecConfig.Unknown's real backend; a read failure denies.
func (s *DbMcpService) execUnknown() string {
	settings, err := s.Deps.Repos.Settings.GetAll()
	if err != nil {
		slog.Warn("db mcp: read exec unknown setting, denying", "scope", "dbmcp", "err", err)
		return string(execcmd.Deny)
	}
	return settings.DbMcp.ExecUnknown
}

// execDockerContexts maps docker context names to their endpoint hosts.
func (s *DbMcpService) execDockerContexts() (map[string]string, error) {
	if s.ExecDockerContexts == nil {
		return nil, nil
	}
	list, err := s.ExecDockerContexts()
	if err != nil {
		return nil, err
	}
	out := make(map[string]string, len(list))
	for _, c := range list {
		out[c.Name] = c.Host
	}
	return out, nil
}

func (s *DbMcpService) execReview() map[string]execcmd.ReviewClasses {
	settings, err := s.Deps.Repos.Settings.GetAll()
	if err != nil {
		slog.Warn("db mcp: read exec review setting, holding results for review", "scope", "dbmcp", "err", err)
		all := execcmd.ReviewClasses{Read: true, Write: true, Destructive: true}
		out := map[string]execcmd.ReviewClasses{}
		for _, e := range execcmd.Entries() {
			out[e.Binary] = all
		}
		return out
	}
	return settings.DbMcp.ExecReview
}

func (s *DbMcpService) execTimeCapScale() float64 {
	if s.ExecTimeCapScale == nil {
		return 0
	}
	return s.ExecTimeCapScale()
}

func (s *DbMcpService) execConfig() *dbmcp.ExecConfig {
	if s.ExecEnv == nil || s.Deps.Router == nil || s.Execs == nil {
		return nil
	}
	cfg := &dbmcp.ExecConfig{
		Enabled: s.execTool, Unknown: s.execUnknown, Review: s.execReview, Env: s.ExecEnv, DockerContexts: s.execDockerContexts,
		TimeCapScale: s.execTimeCapScale,
		Rules:        func() (execrules.Set, error) { return ExecRuleSet(s.Deps.Repos.Settings) },
		Recorder:     s.Execs,
	}
	cfg.Git = s.Git
	return cfg
}

// startIfEnabled is the boot call: failure is logged, never fatal. Unexported, as a bound Start
// would bypass the settings leaf.
func (s *DbMcpService) startIfEnabled() {
	s.embedded.StartIfEnabled("dbmcp", func() (bool, error) {
		settings, err := s.Deps.Repos.Settings.GetAll()
		if err != nil {
			return false, err
		}
		return settings.DbMcp.ServerEnabled, nil
	})
}

func (s *DbMcpService) stop() {
	s.embedded.Stop()
}

// StartDbMcpIfEnabled and StopDbMcp are app wiring's boot and shutdown hooks, package-level like
// startIfEnabled.
func StartDbMcpIfEnabled(s *DbMcpService) { s.startIfEnabled() }
func StopDbMcp(s *DbMcpService)           { s.stop() }

// DbMcpSetEnabledArgs is the argument of SetEnabled.
type DbMcpSetEnabledArgs struct {
	Enabled bool `json:"enabled"`
}

// SetEnabled patches the settings leaf and starts or stops the instance in one call, skipping
// draft/Save.
func (s *DbMcpService) SetEnabled(args DbMcpSetEnabledArgs) (DbMcpStatus, error) {
	merged, err := s.Deps.Repos.Settings.Set(model.SettingsPatch{
		DbMcp: &model.DbMcpPatch{ServerEnabled: &args.Enabled},
	})
	if err != nil {
		return DbMcpStatus{}, ipcerr.InternalErr(err)
	}
	s.Deps.Events.Emit(ChannelSettingsChanged, merged)

	st, err := s.embedded.SetRunning(args.Enabled)
	if err != nil {
		slog.Warn("db mcp: start on enable", "scope", "dbmcp", "err", err)
	}
	return st, nil
}

// Regenerate mints a fresh token for the running instance without touching setting or lifecycle; a
// no-op when nothing runs.
func (s *DbMcpService) Regenerate() DbMcpStatus {
	s.embedded.Mu.Lock()
	defer s.embedded.Mu.Unlock()
	if s.embedded.Server == nil {
		return s.embedded.StatusLocked()
	}
	path := mcpauth.PathNamed(config.KiraSpaceHome(), dbMcpTokenName)
	plain, rec, err := mcpauth.MintTTL(mcpauth.TTL)
	if err != nil {
		slog.Warn("db mcp: regenerate token", "scope", "dbmcp", "err", err)
		return s.embedded.StatusLocked()
	}
	if err := mcpauth.Save(path, rec); err != nil {
		slog.Warn("db mcp: persist regenerated token", "scope", "dbmcp", "err", err)
		return s.embedded.StatusLocked()
	}
	// Rotation rewrites this file without re-registration, so a stale mirror would defeat
	// Regenerate.
	if err := mcpauth.SaveHelperToken(mcpauth.HelperTokenPathNamed(config.KiraSpaceHome(), dbMcpTokenName), plain); err != nil {
		slog.Warn("db mcp: persist regenerated helper token", "scope", "dbmcp", "err", err)
		return s.embedded.StatusLocked()
	}
	s.embedded.Server.SetToken(rec)
	return s.embedded.StatusLocked()
}

// DbMcpInstallResult is harness.InstallResult's wire projection.
type DbMcpInstallResult struct {
	Outcome string   `json:"outcome"`
	Detail  string   `json:"detail"`
	Probed  []string `json:"probed"`
}

func toWireDbMcpInstallResult(r harness.InstallResult) DbMcpInstallResult {
	return DbMcpInstallResult{Outcome: r.Outcome, Detail: r.Detail, Probed: r.Probed}
}

// InstallAgent never returns a Go error, matching MCPInstaller.Install's contract.
func (s *DbMcpService) InstallAgent(ctx context.Context) DbMcpInstallResult {
	// The lock covers only the state check: the spawn can take 30 s, so holding mu would block
	// Status, the toggle and quit.
	s.embedded.Mu.Lock()
	srv := s.embedded.Server
	if srv == nil || !helperTokenValid(srv) {
		s.embedded.Mu.Unlock()
		return DbMcpInstallResult{Outcome: harness.OutcomeNotFound}
	}
	url := srv.URL()
	s.embedded.Mu.Unlock()
	helperPath := mcpauth.HeaderHelperScriptPath(config.KiraSpaceHome())
	return toWireDbMcpInstallResult(s.Installer.Install(ctx, dbMcpServerName, url, helperPath))
}

// DbMcpApprovalArgs names one held run_query result.
type DbMcpApprovalArgs struct {
	RequestID string `json:"requestId"`
}

type DbMcpPendingResponse struct {
	RequestID string `json:"requestId"`
	Text      string `json:"text"`
	IsError   bool   `json:"isError"`
	// Raw is the rendered result select read; empty without select.
	Raw string `json:"raw"`
	// Keep is what keep stores once the result is sent: previews, empty for a secret.
	Keep []DbMcpPendingKeep `json:"keep"`
}

// DbMcpPendingKeep is one kept value: name, type, size and a preview (empty for a secret).
type DbMcpPendingKeep struct {
	Name             string `json:"name"`
	Type             string `json:"type"`
	Items            int    `json:"items"`
	Bytes            int    `json:"bytes"`
	Secret           bool   `json:"secret"`
	Preview          string `json:"preview"`
	PreviewTruncated bool   `json:"previewTruncated"`
}

// PendingResponse returns the exact text the AI client receives if the user sends requestID's
// result; NotFound once resolved or not response-stage.
func (s *DbMcpService) PendingResponse(args DbMcpApprovalArgs) (DbMcpPendingResponse, error) {
	if args.RequestID == "" {
		return DbMcpPendingResponse{}, ipcerr.Required("requestId")
	}
	r, ok := s.Approvals.ResponseFor(args.RequestID)
	if !ok {
		return DbMcpPendingResponse{}, ipcerr.NotFoundNamed("result under review")
	}
	out := DbMcpPendingResponse{RequestID: args.RequestID, Text: r.Text, IsError: r.IsError, Raw: r.Raw, Keep: []DbMcpPendingKeep{}}
	for _, k := range r.Keep {
		out.Keep = append(out.Keep, DbMcpPendingKeep(k))
	}
	return out, nil
}
