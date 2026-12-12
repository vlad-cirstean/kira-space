package agentmcp

import (
	"context"
	"errors"
	"fmt"
	"net/http"
	"path/filepath"
	"slices"
	"strconv"
	"strings"
	"sync"
	"time"

	"github.com/google/jsonschema-go/jsonschema"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"github.com/kirathecat/kira-studio/internal/mcphttp"
	"github.com/kirathecat/kira-studio/internal/tokenauth"
	"github.com/modelcontextprotocol/go-sdk/auth"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

const (
	finishStatusDone = "done"
	finishStatusFail = "failed"
	finishStatusNeed = "needs_input"
)

// Finish is one finish_step call; Reason, ConflictedFiles, LastGitError and Tried are optional
// failure detail.
type Finish struct {
	Status, Summary, Reason string // Summary is unset: finish_step takes no summary
	ConflictedFiles         []string
	LastGitError, Tried     string
}

type FinishFunc func(runID string, f Finish)

const (
	maxFinishText    = 1 << 10
	maxFinishGitErr  = 4 << 10
	maxFinishFiles   = 200
	maxFinishFileLen = 1 << 10
)

// Grant is what one registration may do: a run grant reports through finish_step, a Space grant
// acts on TaskID alone.
type Grant struct {
	RunID  string
	TaskID string
	// SessionID is the Kira session record behind the call; "" outside ADE.
	SessionID string
	Space     bool
	// Git, when set, adds the git tool for those worktrees.
	Git *GitGrant
	// Results are the step's declared results; finish_step's status is one of their ids or
	// needs_input; empty means done and failed.
	Results []ResultSpec
	// Review, on a run grant, adds the state action review.reply for those comment ids.
	Review *ReviewGrant
	// Sandbox, on a run grant, adds the remote.fetch and branch.push actions a sandboxed agent
	// cannot do.
	Sandbox *SandboxGrant
	// Role is the agent's part: RoleOrchestrator for the task's session with no run, RoleStep for a
	// run. It keys the orchestrator rows of state.
	Role string
	// Spawn adds create_task: a top-level task's orchestrator.
	Spawn bool
	// StepID is the stage a task session without a run was opened for.
	StepID string
	// Agent is the provider whose CLI the run uses; it writes the grant's MCP config.
	Agent   harness.Provider
	Extra   []harness.MCPServer
	OneShot bool
	// RunnerPort, when set, is the loopback port of the runner's MCP proxy the agent reaches this
	// server through. The grant then persists (Options.Store) so the token outlives this process.
	RunnerPort int
}

type ResultSpec struct {
	ID, Description string
	OK              bool
}

var implicitResults = []ResultSpec{{ID: finishStatusDone, OK: true}, {ID: finishStatusFail}}

func IsImplicit(results []ResultSpec) bool {
	return len(results) == 0 || slices.Equal(results, implicitResults)
}

func resultsOrImplicit(r []ResultSpec) []ResultSpec {
	if len(r) == 0 {
		return implicitResults
	}
	return r
}

type registration struct {
	id         uint64 // unique per registration: one run id may register again before the first releases
	finished   bool   // a OneShot grant's finish_step was accepted
	finishing  bool   // a OneShot grant's finish_step is being submitted
	grant      Grant
	hash, salt []byte
	// server carries this run's finish_step schema; nil means the shared server for its flags.
	server *mcp.Server
	// ctx ends when the registration is released or the server closes.
	ctx    context.Context
	cancel context.CancelFunc
}

const grantPrefix = "g"

// Each run gets its own bearer token in a 0600 config file; the token never reaches argv.
type Server struct {
	dir          string
	onFinish     FinishFunc
	space        SpaceTools
	orchestrator OrchestratorTools
	review       ReviewReplier
	sandbox      SandboxGit
	git          GitRunner
	onCall       func(ctx context.Context, c ToolCall) (context.Context, func(isError bool, text string, err error))
	prompts      llmprompts.Source
	store        tokenauth.Store
	provider     func(id string) harness.Provider

	mu      sync.Mutex
	seq     uint64
	tokens  []registration
	httpSrv *mcphttp.Server
	closed  bool
	// shared holds the per-flags servers of the revision sharedRev; a prompt edit rebuilds them.
	shared    map[toolSet]*mcp.Server
	sharedRev uint64

	// rowMu orders a grant row's finished write against its delete: a release never lets a write
	// that started before it re-create the row afterwards.
	rowMu sync.Mutex
}

// Options configure a Server; Space may be nil, in which case a Space grant is refused.
type Options struct {
	Dir          string
	OnFinish     FinishFunc
	Space        SpaceTools
	Orchestrator OrchestratorTools
	Review       ReviewReplier
	SandboxGit   SandboxGit
	// Git runs the git tool's commands; nil refuses git grants.
	Git GitRunner
	// OnToolCall records each tools/call: it returns the handler's ctx and the outcome reporter.
	OnToolCall func(ctx context.Context, c ToolCall) (context.Context, func(isError bool, text string, err error))
	// Prompts resolves tool and instruction texts; nil means the registry defaults.
	Prompts llmprompts.Source
	// Store keeps the grants of runner agents (Grant.RunnerPort) across restarts; nil refuses them.
	Store tokenauth.Store
	// Provider resolves a stored grant's provider id when it is restored.
	Provider func(id string) harness.Provider
}

// NewServer returns a stopped Server; config files go in o.Dir (created 0700).
func NewServer(o Options) *Server {
	if o.Prompts == nil {
		o.Prompts = llmprompts.Defaults()
	}
	return &Server{dir: o.Dir, onFinish: o.OnFinish, space: o.Space, orchestrator: o.Orchestrator, review: o.Review, sandbox: o.SandboxGit, git: o.Git, onCall: o.OnToolCall, prompts: o.Prompts, store: o.Store, provider: o.Provider}
}

type finishArgs struct {
	Status          string   `json:"status"`
	Reason          string   `json:"reason,omitempty"`
	ConflictedFiles []string `json:"conflictedFiles,omitempty"`
	LastGitError    string   `json:"lastGitError,omitempty"`
	Tried           string   `json:"tried,omitempty"`
}

// checkFinish bounds the call's text fields; the error names the field.
func checkFinish(a finishArgs) string {
	for _, f := range []struct {
		name string
		v    string
		max  int
	}{{"reason", a.Reason, maxFinishText}, {"tried", a.Tried, maxFinishText}, {"lastGitError", a.LastGitError, maxFinishGitErr}} {
		if len(f.v) > f.max {
			return fmt.Sprintf("%s is too long: at most %d bytes", f.name, f.max)
		}
	}
	if len(a.ConflictedFiles) > maxFinishFiles {
		return fmt.Sprintf("conflictedFiles has too many entries: at most %d", maxFinishFiles)
	}
	for _, f := range a.ConflictedFiles {
		if len(f) > maxFinishFileLen {
			return fmt.Sprintf("a conflictedFiles entry is too long: at most %d bytes", maxFinishFileLen)
		}
	}
	return ""
}

// statusIDs are the values finish_step's status takes for results: their ids, then needs_input.
func statusIDs(results []ResultSpec) []string {
	results = resultsOrImplicit(results)
	ids := make([]string, 0, len(results)+1)
	for _, r := range results {
		ids = append(ids, r.ID)
	}
	return append(ids, finishStatusNeed)
}

// needsReason reports whether status is needs_input or a not-ok result, which must say why.
func needsReason(results []ResultSpec, status string) bool {
	if status == finishStatusNeed {
		return true
	}
	for _, r := range resultsOrImplicit(results) {
		if r.ID == status {
			return !r.OK
		}
	}
	return false
}

func (s *Server) finishSchema(results []ResultSpec) (*jsonschema.Schema, error) {
	sch := llmprompts.RequireNonEmpty(llmprompts.InputSchema[finishArgs](s.prompts, llmprompts.HeadlessToolFinishStep.ID(), map[string]any{
		"status": llmprompts.StatusVars{Results: FinishVars(resultsOrImplicit(results)).Results},
	}), "status")
	status := sch.Properties["status"]
	if status == nil {
		return nil, errors.New("agentmcp: finish_step schema has no status")
	}
	status.Enum = nil
	for _, id := range statusIDs(results) {
		status.Enum = append(status.Enum, id)
	}
	return sch, nil
}

// toolSet keys the shared servers; finish is finish_step, for a run with no Space grant.
type toolSet struct {
	finish, space, git, review, sandbox, push, orchestrator, spawn bool
}

func (ts toolSet) state() bool { return ts.space || ts.review || ts.sandbox }

func (ts toolSet) any() bool { return ts.finish || ts.space || ts.git || ts.state() }

func (s *Server) toolSetOf(g Grant) toolSet {
	return toolSet{
		finish: g.RunID != "" && !g.Space, space: g.Space, git: g.Git != nil,
		review: g.Review != nil, sandbox: g.Sandbox != nil, push: g.Sandbox != nil && g.Sandbox.Push,
		orchestrator: g.Space && g.Role == RoleOrchestrator, spawn: g.Space && g.Spawn,
	}
}

// buildMCPServer returns a grant's tool set, so an agent never lists a tool it cannot call.
func (s *Server) buildMCPServer(ts toolSet, results []ResultSpec) *mcp.Server {
	opts := &mcp.ServerOptions{}
	if ts.space {
		opts.Instructions = llmprompts.HeadlessSpaceInstructions.Text(s.prompts, llmprompts.NoVars{})
	}
	srv := mcp.NewServer(&mcp.Implementation{Name: ServerName, Title: "Kira Space", Version: "1"}, opts)
	if ts.finish {
		schema, err := s.finishSchema(results)
		if err != nil {
			panic(err) // the schema derives from a fixed type: a failure is a programming error
		}
		mcp.AddTool(srv, &mcp.Tool{
			Name:        "finish_step",
			Description: llmprompts.HeadlessToolFinishStep.Text(s.prompts, llmprompts.NoVars{}),
			InputSchema: schema,
		}, s.finishStep)
	}
	if ts.state() {
		s.addStateTool(srv, ts)
	}
	if ts.git {
		s.addGitTool(srv)
	}
	if ts.spawn {
		s.addOrchestratorTools(srv)
	}
	s.refuseAfterFinish(srv)
	s.recordCalls(srv)
	return srv
}

// stepFinished is the refusal a OneShot grant gets after its accepted finish_step.
// The agent's part on a task.
const (
	RoleOrchestrator = "orchestrator"
	RoleStep         = "step"
)

const stepFinished = "step already finished"

const finishBusy = "another finish call of this step is still being processed; do not repeat it, wait for its result"

// claimFinish takes a OneShot grant's finish slot before any side effect, so parallel calls cannot
// both submit. refuse is set when the step finished or another call holds the slot; the caller
// releases a claim whose submit failed.
func (s *Server) claimFinish(info *auth.TokenInfo) (release func(), refuse string) {
	r, ok := s.registered(info)
	if !ok {
		return func() {}, ""
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	for i := range s.tokens {
		if s.tokens[i].id != r.id {
			continue
		}
		switch {
		case s.tokens[i].finished:
			return nil, stepFinished
		case s.tokens[i].finishing:
			return nil, finishBusy
		}
		s.tokens[i].finishing = true
		id := r.id
		return func() {
			s.mu.Lock()
			defer s.mu.Unlock()
			for j := range s.tokens {
				if s.tokens[j].id == id {
					s.tokens[j].finishing = false
				}
			}
		}, ""
	}
	return func() {}, ""
}

// markFinished flags the registration behind info; false when it was already flagged.
func (s *Server) markFinished(info *auth.TokenInfo) bool {
	r, ok := s.registered(info)
	if !ok {
		return true
	}
	type write struct {
		id         uint64
		grant      Grant
		hash, salt []byte
	}
	var writes []write
	s.mu.Lock()
	for i := range s.tokens {
		if s.tokens[i].id == r.id {
			if s.tokens[i].finished {
				s.mu.Unlock()
				return false
			}
			s.tokens[i].finished = true
			if g := s.tokens[i].grant; g.RunnerPort > 0 {
				writes = append(writes, write{s.tokens[i].id, g, s.tokens[i].hash, s.tokens[i].salt})
			}
		}
	}
	s.mu.Unlock()
	// The database write runs unlocked: a slow one never stalls every agent's token lookup. A
	// failed write leaves the next restart with an unfinished grant.
	for _, w := range writes {
		s.persistFinished(w.id, w.grant, w.hash, w.salt)
	}
	return true
}

// refuseAfterFinish answers every tools/call of a finished OneShot grant, so a late call never
// changes state.
func (s *Server) refuseAfterFinish(srv *mcp.Server) {
	srv.AddReceivingMiddleware(func(next mcp.MethodHandler) mcp.MethodHandler {
		return func(ctx context.Context, method string, req mcp.Request) (mcp.Result, error) {
			if cr, ok := req.(*mcp.CallToolRequest); ok && method == "tools/call" && cr.Extra != nil {
				if r, ok := s.registered(cr.Extra.TokenInfo); ok && r.finished {
					return toolError(stepFinished), nil
				}
			}
			return next(ctx, method, req)
		}
	})
}

// registered resolves the registration behind a request; a released registration fails at once.
func (s *Server) registered(info *auth.TokenInfo) (registration, bool) {
	if info == nil || len(info.UserID) <= len(grantPrefix) {
		return registration{}, false
	}
	id, err := strconv.ParseUint(info.UserID[len(grantPrefix):], 10, 64)
	if err != nil {
		return registration{}, false
	}
	s.mu.Lock()
	defer s.mu.Unlock()
	for _, t := range s.tokens {
		if t.id == id {
			return t, true
		}
	}
	return registration{}, false
}

func (s *Server) grant(info *auth.TokenInfo) (Grant, bool) {
	r, ok := s.registered(info)
	return r.grant, ok
}

func toolError(text string) *mcp.CallToolResult {
	return &mcp.CallToolResult{Content: []mcp.Content{&mcp.TextContent{Text: text}}, IsError: true}
}

func (s *Server) finishStep(ctx context.Context, req *mcp.CallToolRequest, args finishArgs) (*mcp.CallToolResult, any, error) {
	var info *auth.TokenInfo
	if req.Extra != nil {
		info = req.Extra.TokenInfo
	}
	g, ok := s.grant(info)
	if !ok || g.RunID == "" {
		return nil, nil, errors.New("finish_step: no run behind this call")
	}
	ack, refuse, err := s.finishRun(ctx, req, g, args)
	switch {
	case err != nil:
		return fail("finish_step", err), nil, nil
	case refuse != "":
		return toolError(refuse), nil, nil
	}
	return &mcp.CallToolResult{Content: s.finishContent(ctx, req, ack, g)}, nil, nil
}

// finishRun checks and records a finish; refuse is fixable by the agent, err an engine failure.
func (s *Server) finishRun(ctx context.Context, req *mcp.CallToolRequest, g Grant, args finishArgs) (ack, refuse string, err error) {
	var info *auth.TokenInfo
	if req.Extra != nil {
		info = req.Extra.TokenInfo
	}
	if allowed := statusIDs(g.Results); !slices.Contains(allowed, args.Status) {
		return "", fmt.Sprintf("status must be one of: %s", strings.Join(allowed, ", ")), nil
	}
	if needsReason(g.Results, args.Status) && strings.TrimSpace(args.Reason) == "" {
		return "", fmt.Sprintf("reason is required when status is %q.", args.Status), nil
	}
	if msg := checkFinish(args); msg != "" {
		return "", msg, nil
	}
	if g.OneShot {
		release, why := s.claimFinish(info)
		if why != "" {
			return "", why, nil
		}
		// Held through the submit and the record; markFinished then makes the slot permanent.
		defer release()
	}
	var submitted, summary string
	if g.Space && g.TaskID != "" && s.space != nil {
		call := SpaceCall{TaskID: g.TaskID, RunID: g.RunID, StepID: g.StepID, SessionID: g.SessionID, Role: g.Role}
		cctx, done := s.callCtx(ctx, req)
		out, err := s.space.SubmitForFinish(cctx, call, args.Status, isOKStatus(g.Results, args.Status))
		done()
		if err != nil {
			return "", "", err
		}
		if out.Refuse != "" {
			return "", out.Refuse, nil
		}
		submitted, summary = out.Reply, out.Summary
	}
	if summary == "" && isOKStatus(g.Results, args.Status) {
		summary = strings.TrimSpace(args.Reason) // no draft (smart script or step, rebase): the reason is the one-line result
	}
	if g.OneShot && !s.markFinished(info) {
		return "", stepFinished, nil
	}
	s.onFinish(g.RunID, Finish{
		Status: args.Status, Reason: args.Reason, Summary: summary, ConflictedFiles: args.ConflictedFiles,
		LastGitError: args.LastGitError, Tried: args.Tried,
	})
	ack = llmprompts.HeadlessFinishStepAck.Text(s.prompts, llmprompts.NoVars{})
	if submitted != "" {
		ack = submitted + "\n" + ack
	}
	return ack, "", nil
}

func isOKStatus(results []ResultSpec, status string) bool {
	for _, r := range resultsOrImplicit(results) {
		if r.ID == status {
			return r.OK
		}
	}
	return false
}

func (s *Server) verify(_ context.Context, token string, _ *http.Request) (*auth.TokenInfo, error) {
	s.mu.Lock()
	defer s.mu.Unlock()
	for _, t := range s.tokens {
		if tokenauth.Verify(token, t.hash, t.salt) {
			return &auth.TokenInfo{UserID: grantPrefix + strconv.FormatUint(t.id, 10), Expiration: time.Now().Add(24 * time.Hour)}, nil
		}
	}
	return nil, auth.ErrInvalidToken
}

// startLocked binds the listener and begins serving; s.mu is held.
func (s *Server) startLocked() error {
	if s.closed {
		return errors.New("agentmcp: server is closed")
	}
	if s.httpSrv != nil {
		return nil
	}
	h, err := mcphttp.Listen(mcphttp.Options{
		Server: func(r *http.Request) *mcp.Server {
			reg, ok := s.registered(auth.TokenInfoFromContext(r.Context()))
			if !ok {
				return nil
			}
			if reg.server != nil {
				return reg.server
			}
			return s.sharedServer(s.toolSetOf(reg.grant))
		},
		Verify: s.verify,
	})
	if err != nil {
		return fmt.Errorf("agentmcp: bind: %w", err)
	}
	s.httpSrv = h
	go func() { _ = h.Serve() }()
	return nil
}

// sharedServer returns the tool set for a grant's flags, rebuilt when a prompt edit moves the
// revision.
func (s *Server) sharedServer(key toolSet) *mcp.Server {
	s.mu.Lock()
	defer s.mu.Unlock()
	if rev := s.prompts.Revision(); s.shared == nil || rev != s.sharedRev {
		s.shared = map[toolSet]*mcp.Server{}
		s.sharedRev = rev
	}
	srv := s.shared[key]
	if srv == nil && key.any() {
		srv = s.buildMCPServer(key, nil)
		s.shared[key] = srv
	}
	return srv
}

// checkGrant validates a grant against the server's tools and normalizes its parts.
func (s *Server) checkGrant(g Grant) (Grant, error) {
	if g.RunID == "" && !g.Space {
		return g, errors.New("agentmcp: grant allows nothing")
	}
	if g.Space && (g.TaskID == "" || s.space == nil) {
		return g, errors.New("agentmcp: space grant needs a task and space tools")
	}
	if g.Agent == nil {
		return g, errors.New("agentmcp: grant needs a provider")
	}
	if g.RunnerPort != 0 && (s.store == nil || persistKey(g) == "") {
		return g, errors.New("agentmcp: a runner grant needs a grant store and a session or run")
	}
	if g.Spawn && (!g.Space || s.orchestrator == nil) {
		return g, errors.New("agentmcp: spawn grant needs a space grant and orchestrator tools")
	}
	if g.Git != nil {
		if s.git == nil {
			return g, errors.New("agentmcp: git grant needs a git runner")
		}
		wts := make([]string, len(g.Git.Worktrees))
		for i, w := range g.Git.Worktrees {
			wts[i] = filepath.Clean(w)
		}
		g.Git = &GitGrant{Worktrees: wts, Push: g.Git.Push}
	}
	if g.Review != nil {
		if g.RunID == "" || s.review == nil {
			return g, errors.New("agentmcp: review grant needs a run and a review replier")
		}
		g.Review = &ReviewGrant{CommentIDs: slices.Clone(g.Review.CommentIDs)}
	}
	if g.Sandbox != nil {
		if g.RunID == "" || s.sandbox == nil {
			return g, errors.New("agentmcp: sandbox grant needs a run and sandbox git tools")
		}
		g.Sandbox = &SandboxGrant{Push: g.Sandbox.Push}
	}
	return g, nil
}

// Register mints a token, writes the grant's MCP config and returns its path; release deletes only
// that registration.
func (s *Server) Register(g Grant) (configPath string, release func(), err error) {
	g, err = s.checkGrant(g)
	if err != nil {
		return "", nil, err
	}
	servers, err := extraServers(g.Extra)
	if err != nil {
		return "", nil, err
	}
	perRun := s.perRunServer(g)
	plain, hash, salt, err := tokenauth.Mint()
	if err != nil {
		return "", nil, err
	}
	if err := fileservice.HostPrivate().MkdirAll(s.dir); err != nil {
		return "", nil, fmt.Errorf("agentmcp: config dir: %w", err)
	}
	s.mu.Lock()
	if err := s.startLocked(); err != nil {
		s.mu.Unlock()
		return "", nil, err
	}
	url := s.httpSrv.URL()
	if g.RunnerPort > 0 {
		url = runnerURL(g.RunnerPort)
	}
	id := s.addLocked(registration{grant: g, hash: hash, salt: salt, server: perRun})
	s.mu.Unlock()
	if g.RunnerPort > 0 {
		if err := s.persist(g, hash, salt, false); err != nil {
			s.forget(id)
			return "", nil, fmt.Errorf("agentmcp: store grant: %w", err)
		}
	}

	cfg, err := g.Agent.MCPConfig(append([]harness.MCPServer{{Name: ServerName, URL: url, Headers: map[string]string{"Authorization": "Bearer " + plain}, Timeout: harness.MCPCallTimeout}}, servers...))
	name := g.RunID
	if name == "" {
		name = "task-" + g.TaskID
	}
	path := filepath.Join(s.dir, fmt.Sprintf("%s-%d.mcp.json", name, id))
	if err == nil {
		err = fileservice.HostPrivate().WriteFile(path, cfg, 0o600)
	}
	release = func() {
		_ = fileservice.Host().Remove(path)
		s.forget(id)
		s.unpersist(g, hash)
	}
	if err != nil {
		release()
		return "", nil, fmt.Errorf("agentmcp: write mcp config: %w", err)
	}
	return path, release, nil
}

// extraServers checks a grant's extra servers: each needs a unique name other than ServerName.
func extraServers(in []harness.MCPServer) ([]harness.MCPServer, error) {
	seen := map[string]bool{ServerName: true}
	for _, e := range in {
		if e.Name == "" || seen[e.Name] {
			return nil, fmt.Errorf("agentmcp: extra server name %q is empty or duplicate", e.Name)
		}
		seen[e.Name] = true
	}
	return slices.Clone(in), nil
}

func (s *Server) forget(id uint64) {
	s.mu.Lock()
	defer s.mu.Unlock()
	kept := s.tokens[:0]
	for _, t := range s.tokens {
		if t.id != id {
			kept = append(kept, t)
		} else if t.cancel != nil {
			t.cancel()
		}
	}
	s.tokens = kept
}

// callCtx also ends ctx when the registration is released, so a blocking tool call stops with its
// run.
func (s *Server) callCtx(ctx context.Context, req *mcp.CallToolRequest) (context.Context, func()) {
	var info *auth.TokenInfo
	if req.Extra != nil {
		info = req.Extra.TokenInfo
	}
	reg, ok := s.registered(info)
	if !ok || reg.ctx == nil {
		return ctx, func() {}
	}
	merged, cancel := context.WithCancel(ctx)
	stop := context.AfterFunc(reg.ctx, cancel)
	return merged, func() { stop(); cancel() }
}

// Port is the loopback port the server listens on, 0 before the first Register.
func (s *Server) Port() int {
	s.mu.Lock()
	defer s.mu.Unlock()
	if s.httpSrv == nil {
		return 0
	}
	return s.httpSrv.Port()
}

func (s *Server) Close() error {
	s.mu.Lock()
	s.closed = true
	h := s.httpSrv
	for _, t := range s.tokens {
		if t.cancel != nil {
			t.cancel()
		}
	}
	s.httpSrv, s.tokens = nil, nil
	s.mu.Unlock()
	if h == nil {
		return nil
	}
	return h.Shutdown()
}
