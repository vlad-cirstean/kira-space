// Package dbmcp is the local DB MCP server: lists connections, browses metadata and runs queries through
// the existing adapter layer over a loopback-only Streamable HTTP listener (DefaultPort 8766, go-sdk/mcp).
// mcpauth owns the bearer token. Embedded only: it needs the app's live adapters and keychain secrets.
package dbmcp

import (
	"context"
	"fmt"
	"log/slog"
	"runtime/debug"
	"sort"
	"sync"
	"time"

	"github.com/google/jsonschema-go/jsonschema"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/config"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mask"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/maskreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/mcpauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/page"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/tree"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"github.com/kirathecat/kira-studio/internal/mcpcall"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// DefaultPort is the one port this instance binds; bindHTTP refuses to start rather than fall back to an
// ephemeral port, since every existing registration names this one.
const DefaultPort = 8766

// EphemeralPort as Config.Port asks the OS for a free loopback port (test seam: parallel tests cannot share DefaultPort).
const EphemeralPort = -1

// TokenProvider resolves this instance's 7-day-rotating token; one DB MCP instance exists per app process and
// Space home, so no repo-id slug keys it.
type TokenProvider func() (rec mcpauth.Record, plain string, minted bool, err error)

// ConnectionsReader is the consumer-declared interface over *connections.Service: the three methods list, access.go and run_query use.
type ConnectionsReader interface {
	List() ([]model.ConnectionSummary, error)
	StateOf(connectionID string) model.ConnectionState
	ConnectContext(ctx context.Context, connectionID string) (model.ConnectionState, error)
}

// MetadataReader is the consumer-declared interface over *tree.Service, describe's backend.
type MetadataReader interface {
	Children(ctx context.Context, connectionID, path string, refresh bool) (tree.ChildrenResult, error)
	Describe(ctx context.Context, connectionID, path string, refresh bool, tabID *string) (tree.DescribeResult, error)
	SchemaColumns(ctx context.Context, connectionID, path string, refresh bool) (tree.SchemaColumnsResult, error)
}

// QueryRunner is the consumer-declared interface over *adapterhost.Router's Execute and ClassifyStatement:
// run_query's only path into the adapter layer, shared with the console.
type QueryRunner interface {
	Execute(ctx context.Context, req adapterhost.ExecuteRequestWire) (adapterhost.ExecuteResponse, error)
	// ExecuteRead runs a read-mode request on the connection's read lane: a second adapter on the
	// engine's read-only session. It never falls back to the main adapter.
	ExecuteRead(ctx context.Context, req adapterhost.ExecuteRequestWire) (adapterhost.ExecuteResponse, error)
	// Browse reads one structured page on the read lane (browse_table); it never writes.
	Browse(ctx context.Context, req adapterhost.BrowseRequest) (page.Page, error)
	BrowseCount(ctx context.Context, req adapterhost.BrowseCountRequest) (adapters.CountResult, error)
	// ClassifyStatement answers what a statement would do (permission gate); an adapter error or a missing
	// adapters.StatementClassifier yields ClassUnknown, never a fatal error.
	ClassifyStatement(ctx context.Context, connectionID, statement string) (adapters.OpClass, error)
}

// laneCloser is the optional QueryRunner half that owns read lanes (*adapterhost.Router).
type laneCloser interface {
	CloseReadLane(ctx context.Context, connectionID string)
	CloseReadLanes(ctx context.Context)
}

// listWatcher is the optional ConnectionsReader half that reports list changes (*connections.Service).
type listWatcher interface {
	OnListChanged(fn func([]model.ConnectionSummary)) (unsubscribe func())
}

// MaskRules is the consumer-declared interface over *maskrules.Service. A nil Config.MaskRules is a construction
// error (New rejects it): nil would silently return unmasked data.
type MaskRules interface {
	// MaskSetFor is run_query's render seam: the folded per-column rule map plus the connection's Masker.
	MaskSetFor(connectionID string) (mask.Set, error)
	// List returns the raw per-rule rows (table_name included, unlike MaskSetFor's folded map) for "table.column: kind".
	List(connectionID string) ([]model.MaskRule, error)
}

// ColumnReview is the consumer-declared interface over *maskreview.Service. A nil Config.ColumnReview is a
// construction error, as for MaskRules: nil would return columns nobody reviewed.
type ColumnReview interface {
	// For is the gate's read: the withheld columns of one connection, checked inline when the last check is stale.
	For(ctx context.Context, summary model.ConnectionSummary) maskreview.Withheld
	// Recheck is For with a live column read of the statement's relations, for result columns the last check
	// cannot vouch for.
	Recheck(ctx context.Context, summary model.ConnectionSummary, req maskreview.Rescan) maskreview.Withheld
	// Cached is the last state without any op, for list.
	Cached(connectionID string) (maskreview.Withheld, bool)
	// MarkStale makes the next For check again, after an MCP write or DDL statement.
	MarkStale(connectionID string)
}

// Config is everything New needs. Zero-value Home takes the documented default; every other field is required.
type Config struct {
	// Port overrides DefaultPort (test seam). Zero means DefaultPort; EphemeralPort an OS-chosen one.
	Port int
	// Home overrides the Space home (a debugging seam) — empty means config.KiraSpaceHome().
	Home string
	// Token resolves this instance's own auth record. Exactly one of Token and Sessions is set.
	Token TokenProvider
	// Sessions makes this the session server: it accepts only these per-launch tokens, never the
	// external one, and binds an ephemeral port only (SessionPool sets both).
	Sessions *SessionTokens
	// Conns, Tree and Query are the backend seams; *connections.Service, *tree.Service and *adapterhost.Router satisfy them.
	Conns ConnectionsReader
	Tree  MetadataReader
	Query QueryRunner
	// Approvals is the prompt-mode broker, required; built once in main.go so the boot-time event subscription
	// survives server restarts.
	Approvals *ApprovalBroker
	// MaskRules resolves a connection's own masking rules and correlation key — required.
	MaskRules MaskRules
	// ColumnReview withholds columns that are new since the user reviewed masking — required.
	ColumnReview ColumnReview
	// ExplainThreshold is the expensive-query row threshold (advanced.expensiveQueryRows), read fresh on every call:
	// a cached one mis-flags queries after a change. Required: a silent default would make heavy-query verdicts wrong.
	ExplainThreshold func() int
	// PreviewResponses reports whether run_query results are held for review (dbMcp.previewResponses), read fresh per
	// call; the default for connections set to inherit. Required: a silent default would send unreviewed data.
	PreviewResponses func() bool
	// Ops backs operations; nil leaves it unregistered. Runs adds
	// script runs to them; nil means none are listed or stoppable.
	Ops OpsControl
	// ExecOps adds the caller's running exec runs to operations; nil leaves them out.
	ExecOps ExecOpsControl
	Runs    ScriptRunControl
	// Scripts backs the script tools; nil leaves them unregistered.
	Scripts ScriptControl
	// API backs exec's curl: the plan and send of a request. Nil leaves curl out.
	API APIRequester
	// Kept backs list (what: temp) and the approval wait on kept values; nil leaves the tool
	// unregistered and refuses every {{plain.*}} or {{secret.*}} reference.
	Kept KeptStore
	// Exec backs the exec tool; nil leaves it unregistered. The tool is also listed only while Exec.Enabled
	// says so.
	Exec *ExecConfig
	// Limits are the limits the server enforces on run_query, beside its built-ins. Nil means none.
	Limits []Limit
	// Prompts resolves the editable instruction and tool texts; nil means the registry defaults.
	Prompts llmprompts.Source
	// Audit records the tool calls of agent sessions; set on the session server only.
	Audit Auditor
	// Logger receives every operational log line. A nil Logger falls back to slog.Default().
	Logger *slog.Logger
}

// Server is the one embedded DB MCP instance: New binds and returns, Close shuts the listener; no index, so no
// readiness gate, sync lock or watcher.
type Server struct {
	cfg Config
	log *slog.Logger

	// tokenMu guards token: Regenerate mutates it while tokenVerifier reads it per request. Plaintext is not kept past
	// New; bridge.dbMcpTokenProviderFor persists it to the helper mirror, which the Command/Install gate verifies against TokenRecord().
	tokenMu sync.RWMutex
	token   mcpauth.Record

	// limits are the enforced run_query limits: built-ins, then cfg.Limits.
	limits []Limit
	// exemptions holds the ids limit refusals mint; it lives here so a prompt-edit rebuild keeps them.
	exemptions *exemptionStore

	// mcp is the tool set for revision mcpRev of the prompts; a prompt edit rebuilds it (server()).
	mcpMu  sync.Mutex
	mcp    *mcp.Server
	mcpRev uint64
	mcpKey toolSetKey
	// mcpGit is the git-scope tool set (one exec tool); gitRev is the prompt revision it was built for.
	mcpGit *mcp.Server
	gitRev uint64

	httpState // http.go's own fields (listener, *http.Server)

	// unwatchList stops the exposure watcher that closes read lanes of un-exposed connections.
	unwatchList func()

	closeOnce sync.Once
}

// serverVersion is a fixed placeholder; no ldflags plumbing.
const serverVersion = "0.0.0"

// New resolves cfg, mints or loads the token, builds the mcp.Server and binds the listener (DefaultPort only);
// call Serve to accept connections.
func New(cfg Config) (*Server, error) {
	if cfg.Home == "" {
		cfg.Home = config.KiraSpaceHome()
	}
	log := cfg.Logger
	if log == nil {
		log = slog.Default()
	}
	if (cfg.Token == nil) == (cfg.Sessions == nil) {
		return nil, fmt.Errorf("dbmcp: exactly one of Config.Token and Config.Sessions is required")
	}
	if cfg.Sessions != nil && cfg.Port != EphemeralPort {
		return nil, fmt.Errorf("dbmcp: a session server binds an ephemeral port only")
	}
	if cfg.Conns == nil || cfg.Tree == nil || cfg.Query == nil {
		return nil, fmt.Errorf("dbmcp: Config.Conns, Config.Tree and Config.Query are required")
	}
	if cfg.Approvals == nil {
		return nil, fmt.Errorf("dbmcp: Config.Approvals is required")
	}
	if cfg.MaskRules == nil {
		return nil, fmt.Errorf("dbmcp: Config.MaskRules is required")
	}
	if cfg.ColumnReview == nil {
		return nil, fmt.Errorf("dbmcp: Config.ColumnReview is required")
	}
	if cfg.ExplainThreshold == nil {
		return nil, fmt.Errorf("dbmcp: Config.ExplainThreshold is required")
	}
	if cfg.PreviewResponses == nil {
		return nil, fmt.Errorf("dbmcp: Config.PreviewResponses is required")
	}

	if e := cfg.Exec; e != nil && (e.Enabled == nil || e.Env == nil || e.Recorder == nil) {
		return nil, fmt.Errorf("dbmcp: Config.Exec needs Enabled, Env and Recorder")
	}

	// plain and minted are unused: cfg.Token already persists a fresh plaintext to the helper mirror before returning.
	var tokenRec mcpauth.Record
	if cfg.Token != nil {
		var err error
		if tokenRec, _, _, err = cfg.Token(); err != nil {
			return nil, fmt.Errorf("dbmcp: resolve token: %w", err)
		}
	}

	limits, err := validateLimits(cfg.Limits)
	if err != nil {
		return nil, err
	}
	s := &Server{
		cfg:        cfg,
		log:        log,
		token:      tokenRec,
		limits:     limits,
		exemptions: newExemptionStore(cfg.Approvals.now),
	}
	s.mcp, s.mcpRev, s.mcpKey = s.buildMCPServer(), s.prompts().Revision(), s.toolSetKey()

	if err := s.bindHTTP(); err != nil {
		return nil, err
	}
	s.watchExposure()
	return s, nil
}

// builtinLimits are the limits every server enforces, ahead of Config.Limits.
func builtinLimits() []Limit { return []Limit{statementTimeoutLimit{}, expensiveQueryLimit{}} }

func validateLimits(in []Limit) ([]Limit, error) {
	seen := map[string]bool{}
	for _, l := range in {
		name := l.Name()
		_, pre := l.(PreLimit)
		_, exec := l.(ExecLimit)
		switch {
		case name == "":
			return nil, fmt.Errorf("dbmcp: a limit has an empty name")
		case seen[name]:
			return nil, fmt.Errorf("dbmcp: duplicate limit %q", name)
		case !pre && !exec:
			return nil, fmt.Errorf("dbmcp: limit %q implements neither PreLimit nor ExecLimit", name)
		}
		seen[name] = true
	}
	out := make([]Limit, 0, len(in)+2)
	for _, b := range builtinLimits() {
		if !seen[b.Name()] {
			out = append(out, b)
		}
	}
	return append(out, in...), nil
}

// watchExposure closes the read lane of a connection the user stops exposing to MCP.
func (s *Server) watchExposure() {
	lanes, ok := s.cfg.Query.(laneCloser)
	watcher, watchable := s.cfg.Conns.(listWatcher)
	if !ok || !watchable {
		return
	}
	s.unwatchList = watcher.OnListChanged(func(list []model.ConnectionSummary) {
		for _, c := range list {
			if !c.McpEnabled {
				lanes.CloseReadLane(context.Background(), c.ID)
			}
		}
	})
}

func (s *Server) prompts() llmprompts.Source {
	if s.cfg.Prompts == nil {
		return llmprompts.Defaults()
	}
	return s.cfg.Prompts
}

// server returns the tool set, rebuilt when a prompt edit moved the revision or the API tools were toggled:
// the HTTP transport is stateless, so the next request already sees the new texts.
func (s *Server) server() *mcp.Server {
	s.mcpMu.Lock()
	defer s.mcpMu.Unlock()
	if rev, key := s.prompts().Revision(), s.toolSetKey(); rev != s.mcpRev || key != s.mcpKey {
		s.mcp, s.mcpRev, s.mcpKey = s.buildMCPServer(), rev, key
	}
	return s.mcp
}

// serverFor is the tool set a request sees: the full one, or exec for git alone for a git-scope session.
func (s *Server) serverFor(scope Scope) *mcp.Server {
	if scope != ScopeGit || !s.gitExecOn() {
		return s.server()
	}
	s.mcpMu.Lock()
	defer s.mcpMu.Unlock()
	if rev := s.prompts().Revision(); s.mcpGit == nil || rev != s.gitRev {
		s.mcpGit, s.gitRev = s.buildGitServer(), rev
	}
	return s.mcpGit
}

// buildGitServer lists only exec, with the git grammar: what every task session without db_mcp gets.
func (s *Server) buildGitServer() *mcp.Server {
	srv := mcp.NewServer(&mcp.Implementation{Name: "kira-studio", Title: "Kira Studio", Version: serverVersion}, nil)
	s.addExecTools(srv, s.prompts(), ScopeGit)
	if s.cfg.Audit != nil {
		mcpcall.Record(srv, s.auditHook)
	}
	return srv
}

// toolSetKey is the settings the tool list depends on besides the prompts: a change rebuilds it.
type toolSetKey struct{ exec, git bool }

func (s *Server) toolSetKey() toolSetKey {
	return toolSetKey{exec: s.execEnabled(), git: s.gitExecOn()}
}

// buildMCPServer is pure registration, no I/O; every handler closes over s and goes through access.go's gates.
func (s *Server) buildMCPServer() *mcp.Server {
	srv := mcp.NewServer(&mcp.Implementation{
		Name:    "kira-studio",
		Title:   "Kira Studio",
		Version: serverVersion,
	}, &mcp.ServerOptions{Instructions: llmprompts.DbmcpInstructions.Text(s.prompts(), llmprompts.NoVars{})})

	src := s.prompts()
	s.addListTool(srv, src)
	mcp.AddTool(srv, &mcp.Tool{
		Name:        "describe",
		Description: llmprompts.DbmcpToolDescribe.Text(src, llmprompts.NoVars{}),
		InputSchema: llmprompts.RequireNonEmpty(llmprompts.InputSchema[describeArgs](src, llmprompts.DbmcpToolDescribe.ID(), nil), "connectionId"),
	}, withPanicRecovery(s, "describe", s.describe))
	mcp.AddTool(srv, &mcp.Tool{
		Name:        "browse_table",
		Description: llmprompts.DbmcpToolBrowseTable.Text(src, llmprompts.NoVars{}),
		InputSchema: browseTableSchema(src),
	}, withPanicRecovery(s, "browse_table", s.browseTable))
	mcp.AddTool(srv, &mcp.Tool{
		Name:        "run_query",
		Description: llmprompts.DbmcpToolRunQuery.Text(src, llmprompts.NoVars{}),
		InputSchema: runQuerySchema(src),
	}, withPanicRecovery(s, "run_query", s.runQuery))
	if s.cfg.Ops != nil {
		s.addOpsTools(srv, src)
	}
	if s.cfg.Scripts != nil {
		s.addScriptTools(srv, src)
	}
	if s.execEnabled() || s.gitExecOn() {
		s.addExecTools(srv, src, ScopeFull)
	}

	if s.cfg.Audit != nil {
		mcpcall.Record(srv, s.auditHook)
	}
	return srv
}

// runQuerySchema is run_query's input schema: mode is required and limited to the three declared modes.
func runQuerySchema(src llmprompts.Source) *jsonschema.Schema {
	sch := llmprompts.RequireNonEmpty(llmprompts.InputSchema[runQueryArgs](src, llmprompts.DbmcpToolRunQuery.ID(),
		map[string]any{"maxRows": llmprompts.LimitVars{Default: runQueryDefaultMaxRows, Max: runQueryMaxMaxRows}}), "connectionId", "sql", "mode")
	sch.Properties["mode"].Enum = []any{modeRead, modeWrite, modeDDL}
	ex := sch.Properties["exemption"]
	ex.Properties["id"].MinLength = jsonschema.Ptr(1)
	ex.Properties["reason"].MinLength = jsonschema.Ptr(1)
	ex.Properties["reason"].MaxLength = jsonschema.Ptr(maxExemptionReasonRunes)
	params := sch.Properties["params"]
	params.MaxItems = jsonschema.Ptr(maxParamEntries)
	params.Items.MinLength = jsonschema.Ptr(1)
	sch.Properties["select"].MaxLength = jsonschema.Ptr(execcmd.SelectExprMax)
	sch.Properties["keep"].MaxProperties = jsonschema.Ptr(execKeepMax)
	return sch
}

func browseScalarSchema(desc string) *jsonschema.Schema {
	return &jsonschema.Schema{Types: []string{"string", "number", "boolean"}, Description: desc}
}

// browseTableSchema is browse_table's input schema: the ops and directions are enums, the counts are
// bounded, and a filter value is a scalar.
func browseTableSchema(src llmprompts.Source) *jsonschema.Schema {
	sch := llmprompts.RequireNonEmpty(llmprompts.InputSchema[browseTableArgs](src, llmprompts.DbmcpToolBrowseTable.ID(),
		map[string]any{"limit": llmprompts.LimitVars{Default: browseDefaultRows, Max: browseMaxRows}}), "connectionId", "path")
	sch.Properties["limit"].Minimum = jsonschema.Ptr(1.0)
	sch.Properties["limit"].Maximum = jsonschema.Ptr(float64(browseMaxRows))
	sch.Properties["offset"].Minimum = jsonschema.Ptr(0.0)
	sch.Properties["offset"].Maximum = jsonschema.Ptr(float64(browseMaxOffset))
	cols := sch.Properties["columns"]
	cols.MaxItems = jsonschema.Ptr(browseMaxColumns)
	filters := sch.Properties["filters"]
	filters.MaxItems = jsonschema.Ptr(browseMaxFilters)
	fi := filters.Items
	ops := make([]any, 0, len(browseOps))
	for op := range browseOps {
		ops = append(ops, op)
	}
	sort.Slice(ops, func(i, j int) bool { return ops[i].(string) < ops[j].(string) })
	fi.Properties["op"].Enum = ops
	fi.Properties["column"].MinLength = jsonschema.Ptr(1)
	fi.Properties["value"] = browseScalarSchema(fi.Properties["value"].Description)
	fi.Properties["values"].Items = browseScalarSchema("")
	fi.Properties["values"].MaxItems = jsonschema.Ptr(browseMaxInValues)
	order := sch.Properties["order"]
	order.MaxItems = jsonschema.Ptr(browseMaxOrder)
	order.Items.Properties["direction"].Enum = []any{"asc", "desc"}
	order.Items.Properties["column"].MinLength = jsonschema.Ptr(1)
	ex := sch.Properties["exemption"]
	ex.Properties["id"].MinLength = jsonschema.Ptr(1)
	ex.Properties["reason"].MinLength = jsonschema.Ptr(1)
	ex.Properties["reason"].MaxLength = jsonschema.Ptr(maxExemptionReasonRunes)
	return sch
}

// withPanicRecovery wraps every tool handler: go-sdk v1.8.0 runs each request in its own goroutine without recover(),
// so a panic would kill the whole desktop app. The recovered message omits the panic value (it could carry row data
// on a masked connection); only the stack is logged.
func withPanicRecovery[In any](s *Server, name string, h func(context.Context, *mcp.CallToolRequest, In) (*mcp.CallToolResult, any, error)) func(context.Context, *mcp.CallToolRequest, In) (*mcp.CallToolResult, any, error) {
	return func(ctx context.Context, req *mcp.CallToolRequest, in In) (res *mcp.CallToolResult, out any, err error) {
		defer func() {
			if r := recover(); r != nil {
				s.log.Error("dbmcp: tool handler panicked", "tool", name, "panic", fmt.Sprintf("%v", r), "stack", string(debug.Stack()))
				res, out, err = errResult("internal error handling this tool call")
			}
		}()
		ctx, cancel := bindRequestCancellation(ctx)
		defer cancel()
		return h(adapterhost.WithOpSource(ctx, adapterhost.OpSourceMCP), req, in)
	}
}

// TokenRecord returns the held auth record (hash, salt, expiry, never the plaintext): the gate bridge.DbMcpService
// checks against the helper mirror file, not an in-memory "this run minted" flag.
func (s *Server) TokenRecord() mcpauth.Record {
	s.tokenMu.RLock()
	defer s.tokenMu.RUnlock()
	return s.token
}

// TokenExpiry returns the held record's expiry (zero until stamped, see mcpauth.LoadOrMintTTL).
func (s *Server) TokenExpiry() time.Time {
	s.tokenMu.RLock()
	defer s.tokenMu.RUnlock()
	return s.token.ExpiresAt
}

// SetToken replaces the live auth record (Regenerate); safe during requests: the next one is checked against the new record.
func (s *Server) SetToken(rec mcpauth.Record) {
	s.tokenMu.Lock()
	defer s.tokenMu.Unlock()
	s.token = rec
}

// Close shuts the HTTP listener down. Idempotent.
func (s *Server) Close() error {
	var err error
	s.closeOnce.Do(func() {
		err = s.closeHTTP()
		if s.unwatchList != nil {
			s.unwatchList()
		}
		// Read lanes are shared with the external instance; a session server leaves them to the idle timeout.
		if lanes, ok := s.cfg.Query.(laneCloser); ok && s.cfg.Sessions == nil {
			lanes.CloseReadLanes(context.Background())
		}
	})
	return err
}
