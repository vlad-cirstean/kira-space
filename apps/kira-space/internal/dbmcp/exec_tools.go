package dbmcp

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"strconv"
	"strings"
	"time"

	"github.com/itchyny/gojq"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/kubernetes"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// ExecConfig backs the exec tool. Nil on Config leaves it unregistered.
type ExecConfig struct {
	// Enabled is the user's switch (dbMcp.execTool), read fresh per call.
	Enabled func() bool
	// Unknown is dbMcp.execUnknown, read fresh per call: "deny" refuses a command outside the subset before any prompt.
	Unknown func() string
	// Rules is the exec rule set (dbMcp.execRules and execDefaults), read fresh per decision. An error means
	// the stored rules are unreadable: every kubectl decision refuses. Nil reads as built-in defaults.
	Rules func() (execrules.Set, error)
	// Review is dbMcp.execReview per tool and effect, read fresh per call; nil sends every result.
	Review func() map[string]execcmd.ReviewClasses
	// Env is the PATH and kubeconfig kubectl runs with.
	Env func() execcmd.Env
	// DockerContexts maps each docker context name to its endpoint host; nil skips the context check.
	DockerContexts func() (map[string]string, error)
	// Recorder records every run as an op row of kind exec.
	Recorder execcmd.Recorder
	// Git runs git for task sessions; nil leaves git out of exec. It is on for every task session
	// whatever Enabled says: the session server lists git alone to a session without db_mcp.
	Git GitExec
}

const (
	execOff        = "exec is turned off in Kira Space's Studio MCP settings"
	execNothingRan = "Nothing ran."
	execOutputMax  = 64 << 10
)

// errExecExit marks a non-zero exit inside a recorded run, so the op row shows a failure.
var errExecExit = errors.New("command exited non-zero")

type execArgs struct {
	Command       string `json:"command"`
	Intent        string `json:"intent"`
	Effect        string `json:"effect"`
	EnvironmentID string `json:"environmentId,omitempty"`
	Select        string `json:"select,omitempty"`
	// Keep maps a kept variable name to a jq filter whose value is stored as a secret for later {{secret.NAME}}.
	Keep          map[string]string `json:"keep,omitempty"`
	OutsideSubset bool              `json:"outsideSubset,omitempty"`
	// Inputs are values only the user has; curl only. The user types them in the approval.
	Inputs []string `json:"inputs,omitempty"`
	// Confirm asks the user to approve the command even when the rules allow it.
	Confirm string `json:"confirm,omitempty"`
	// Review asks the user to review the output before the agent gets it.
	Review bool `json:"review,omitempty"`
}

type execOutput struct {
	ExitCode  int    `json:"exitCode"`
	Stdout    string `json:"stdout"`
	Stderr    string `json:"stderr,omitempty"`
	Truncated bool   `json:"truncated,omitempty"`
	// TempSet and TempNotSet report keep: what was stored (never a value) and what was refused.
	TempSet    []keptSummary `json:"tempSet,omitempty"`
	TempNotSet []keptFailure `json:"tempNotSet,omitempty"`
	// Kira is what Kira Space did around a git call: the task rows it moved, the worktree it adopted.
	Kira []string `json:"kira,omitempty"`
}

// execEnabled says whether exec is listed: wired and switched on.
func (s *Server) execEnabled() bool {
	e := s.cfg.Exec
	return e != nil && e.Enabled != nil && e.Enabled()
}

// gitExecOn says whether task sessions get git through exec: a session server with the git seam wired.
func (s *Server) gitExecOn() bool {
	e := s.cfg.Exec
	return e != nil && e.Git != nil && s.cfg.Sessions != nil
}

// addExecTools registers exec; the grammar in its command argument is generated from the renderer tables.
// A session server lists git alone while exec is off or for a git-scope session.
func (s *Server) addExecTools(srv *mcp.Server, src llmprompts.Source, scope Scope) {
	grammar := execcmd.Grammar()
	gitOnly := scope == ScopeGit || !s.execEnabled()
	if gitOnly {
		grammar = execcmd.GrammarLine("git")
	}
	vars := map[string]any{"command": llmprompts.ExecVars{Grammar: grammar}}
	sch := llmprompts.RequireNonEmpty(llmprompts.InputSchema[execArgs](src, llmprompts.DbmcpToolExec.ID(), vars), "command", "intent", "effect")
	if gitOnly {
		for _, k := range []string{"environmentId", "select", "keep", "outsideSubset"} {
			delete(sch.Properties, k)
		}
	}
	sch.Properties["effect"].Enum = []any{string(execcmd.Read), string(execcmd.Write), string(execcmd.Destructive)}
	mcp.AddTool(srv, &mcp.Tool{
		Name: "exec", Description: llmprompts.DbmcpToolExec.Text(src, llmprompts.NoVars{}), InputSchema: sch,
	}, withPanicRecovery(s, "exec", s.exec))
}

func (s *Server) exec(ctx context.Context, _ *mcp.CallToolRequest, a execArgs) (*mcp.CallToolResult, any, error) {
	id, inSession := SessionFrom(ctx)
	// Every binary but git needs the user's exec switch and a full-scope server; git needs a task session.
	othersOn := s.execEnabled() && id.Scope == ScopeFull
	if !othersOn && !(inSession && s.gitExecOn()) {
		return errResult(execOff)
	}
	intent, msg := confirmText(a.Intent, execNothingRan)
	if msg != "" {
		return errResult(strings.Replace(msg, "confirm is", "intent is", 1))
	}
	if intent == "" {
		return errResult("intent is required: one sentence for the user. " + execNothingRan)
	}
	confirm, msg := confirmText(a.Confirm, execNothingRan)
	if msg != "" {
		return errResult(msg)
	}
	declared := execcmd.Effect(a.Effect)
	if !declared.Valid() {
		return errResult("effect must be read, write or destructive. " + execNothingRan)
	}
	origin := originFrom(ctx)
	script, err := execcmd.Parse(a.Command, origin.Cwd)
	if err != nil {
		return errResult(err.Error())
	}
	isGit := len(script.Stages) > 0 && len(script.Stages[0]) > 0 && script.Stages[0][0].Argv[0] == "git"
	switch {
	case isGit && !(inSession && s.gitExecOn()):
		return errResult("git runs only in a Kira Space task session. " + execNothingRan)
	case !isGit && !othersOn:
		return errResult("exec in this session runs git only. " + execNothingRan)
	}
	if len(script.Stages) != 1 || len(script.Stages[0]) != 1 {
		return errResult("exec refused: pipes and && are not supported yet; send one command per call. " + execNothingRan)
	}
	var sel *gojq.Code
	if a.Select != "" {
		if sel, err = execcmd.CompileSelect(a.Select); err != nil {
			return errResult(err.Error() + ". " + execNothingRan)
		}
	}
	var keeps *execKeep
	if len(a.Keep) > 0 {
		if s.cfg.Kept == nil {
			return errResult("keep needs the kept variable store, which is not available here. " + execNothingRan)
		}
		if keeps, err = compileKeep(a.Keep); err != nil {
			return errResult(err.Error() + ". " + execNothingRan)
		}
	}
	if sel != nil || keeps != nil {
		if argv, ok := execcmd.WithJSONOutput(script.Stages[0][0].Argv); ok {
			script.Stages[0][0].Argv = argv
		}
	}
	cmd := script.Stages[0][0]
	plan, err := execcmd.Classify(script, execcmd.RenderCtx{Worktree: origin.Cwd})
	if err != nil {
		var r *execcmd.Refusal
		if isGit || !a.OutsideSubset || !errors.As(err, &r) || !r.Escapable {
			return errResult(err.Error())
		}
		if plan, err = execcmd.Outside(script, a.Command); err != nil {
			return errResult(err.Error())
		}
	} else if err := execcmd.CheckDeclared(plan, declared); err != nil {
		return errResult(err.Error())
	}
	if (sel != nil || keeps != nil) && plan.Outside {
		return errResult("select and keep apply to commands in the exec list only. " + execNothingRan)
	}
	if a.EnvironmentID != "" && (plan.Outside || plan.Stages[0][0].Curl == nil) {
		return errResult("environmentId applies to curl only. " + execNothingRan)
	}
	if isGit && (sel != nil || keeps != nil || a.EnvironmentID != "") {
		return errResult("select, keep and environmentId do not apply to git. " + execNothingRan)
	}
	if len(a.Inputs) > 0 && (plan.Outside || plan.Stages[0][0].Curl == nil) {
		return errResult("inputs apply to curl only. " + execNothingRan)
	}
	var redact bool
	if len(plan.Stages) > 0 && plan.Stages[0][0].Secrets {
		cmd.Argv, redact = execcmd.SecretOutput(cmd.Argv, sel != nil || keeps != nil)
		plan.Stages[0][0].Argv = cmd.Argv
	}
	run := execRun{redact: redact, s: s, ctx: ctx, plan: plan, cmd: cmd, intent: intent, declared: a.Effect, origin: origin, raw: a.Command, environmentID: a.EnvironmentID, inputs: a.Inputs, confirm: confirm, review: a.Review, sel: sel, selectExpr: a.Select, keeps: keeps}
	switch {
	case isGit:
		return run.git()
	case plan.Outside:
		return run.outside()
	case plan.Stages[0][0].Curl != nil:
		return run.curl()
	}
	if res := plan.Stages[0][0]; res.Binary != "kubectl" {
		if e, ok := execcmd.Lookup(res.Binary); ok {
			return run.cli(e)
		}
	}
	return run.kubectl()
}

// execRun is one exec call past parsing and classification.
type execRun struct {
	s        *Server
	ctx      context.Context
	plan     execcmd.Plan
	cmd      execcmd.Cmd
	intent   string
	declared string
	origin   ApprovalOrigin
	raw      string
	// environmentID is the curl environment the agent picked.
	environmentID string
	// sel is the compiled select filter; selectExpr its text, shown on the card.
	sel        *gojq.Code
	selectExpr string
	// keeps stores filter values as kept secrets.
	keeps *execKeep
	// timeout is the deadline spawn runs under, 0 for none.
	timeout time.Duration
	// inputs are the curl values the user types in the approval.
	inputs []string
	// confirm is the agent's reason to ask even when the rules allow; review its request to see the output.
	confirm string
	review  bool
	// redact cleans Secret values out of the JSON output before anything reads it.
	redact bool
}

func (r execRun) request(base ApprovalRequest) ApprovalRequest {
	base.Subject, base.Class = approvals.KindExecRun, adapters.ClassUnknown
	base.AgentNote, base.Origin = r.intent, r.origin
	base.Reason = ApprovalReasonPermission
	return base
}

// execAnswer is what an approved card hands back: the review tick and the typed values.
type execAnswer struct {
	requested bool
	supplied  SuppliedInputs
}

// ask raises the card; a non-nil result ends the call. policyAsks says the rules asked, so a card raised
// only by the agent's confirm says why. uses are the kept variables the request reads: one that leaves the
// store while the card waits ends the wait.
func (r execRun) ask(req ApprovalRequest, policyAsks bool, uses []agentapi.KeptUse) (execAnswer, *mcp.CallToolResult) {
	if !policyAsks && r.confirm != "" {
		req.Reason, req.AgentNote = ApprovalReasonConfirm, r.confirm
	}
	ctx, stop := r.s.watchKept(r.ctx, uses)
	defer stop()
	outcome, choice, supplied := r.s.cfg.Approvals.RequestInputs(ctx, req)
	if outcome == ApprovalApproved {
		return execAnswer{requested: choice.ReviewResult, supplied: supplied}, nil
	}
	supplied.Wipe()
	var gone *keptGoneError
	if errors.As(context.Cause(ctx), &gone) {
		res, _, _ := errResult(gone.Error())
		return execAnswer{}, res
	}
	res, _, _ := approvalOutcomeError(outcome, "exec "+r.plan.Summary)
	return execAnswer{}, res
}

func (r execRun) dir() string {
	if r.origin.Cwd != "" {
		return r.origin.Cwd
	}
	return os.TempDir()
}

// execCluster finds the exposed cluster whose kube context is name.
func (s *Server) execCluster(ctx context.Context, name string) (kubernetes.Cluster, bool, []string, error) {
	res, err := s.cfg.Kube.Clusters(ctx)
	if err != nil {
		return kubernetes.Cluster{}, false, nil, err
	}
	var exposed []string
	for _, c := range res.Clusters {
		if !kubeExposed(c.Mcp) {
			continue
		}
		if c.Context == name {
			return c, true, nil, nil
		}
		exposed = append(exposed, c.Context)
	}
	return kubernetes.Cluster{}, false, exposed, nil
}

func (r execRun) kubectl() (*mcp.CallToolResult, any, error) {
	s := r.s
	res := r.plan.Stages[0][0]
	var c kubernetes.Cluster
	if s.cfg.Kube != nil && res.Context != "" {
		var found bool
		var exposed []string
		var err error
		if c, found, exposed, err = s.execCluster(r.ctx, res.Context); err != nil {
			return toolError(err)
		}
		if !found {
			return errResult(fmt.Sprintf("no cluster with kube context %q exposed to MCP; exposed: %s. %s", res.Context, strings.Join(exposed, ", "), execNothingRan))
		}
	} else {
		c.Context = res.Context
	}
	d, err := r.decide(res)
	if err != nil {
		return errResult(err.Error())
	}
	if d.Action == execcmd.Deny {
		return errResult(execDenyText(res, r.plan.Effect, d))
	}
	env := s.cfg.Exec.Env()
	bin, lerr := execcmd.LookPath("kubectl", env.Path)
	if lerr != nil {
		return errResult("E_KUBECTL_MISSING: kubectl was not found on the PATH Kira uses for Kubernetes. " + execNothingRan)
	}
	// The rules decide; a kubectl exec subcommand always asks.
	requested := r.review
	if policyAsks := r.plan.Prompt || d.Action != execcmd.Allow; policyAsks || r.confirm != "" {
		req := r.request(ApprovalRequest{
			ConnectionID: c.ID, ConnectionName: c.Context, Kind: "kubernetes", Statement: argvText(res.Argv),
			Exec:        &ApprovalExec{Plan: r.plan, Declared: r.declared, Server: c.Server, Select: r.selectExpr, Keeps: r.keepNames()},
			OfferReview: true, ReviewOn: s.execReviewSetting("kubectl", r.plan.Effect, agentapi.EnvInfo{}),
		})
		ans, res2 := r.ask(req, policyAsks, nil)
		if res2 != nil {
			return res2, nil, nil
		}
		requested = requested || ans.requested
		// The wait can be long: a switch, cluster or rule changed meanwhile wins.
		if !s.execEnabled() {
			return errResult(execOff + ". " + execNothingRan)
		}
		if s.cfg.Kube != nil && res.Context != "" {
			_, still, _, err := s.execCluster(r.ctx, res.Context)
			if err != nil || !still {
				return errResult(fmt.Sprintf("the cluster %q was turned off while the request waited. %s", res.Context, execNothingRan))
			}
		}
		d, err := r.decide(res)
		if err != nil {
			return errResult(err.Error())
		}
		if d.Action == execcmd.Deny {
			return errResult(execDenyText(res, r.plan.Effect, d))
		}
	}
	return r.spawn(bin, execcmd.MinimalEnv(env.Path, env.Kubeconfig), requested)
}

// execList names the registered exec CLIs.
func execList() string {
	var names []string
	for _, e := range execcmd.Entries() {
		names = append(names, e.Binary)
	}
	return strings.Join(names, ", ")
}

// decide judges one kubectl command against the current exec rules.
func (r execRun) decide(res execcmd.Result) (execrules.Decision, error) {
	var set execrules.Set
	if f := r.s.cfg.Exec.Rules; f != nil {
		var err error
		if set, err = f(); err != nil {
			return execrules.Decision{}, errors.New("the exec rules in Settings could not be read; ask the user to replace them. " + execNothingRan)
		}
	}
	return set.Decide(execrules.Request{Tool: res.Binary, Verb: res.Verb, Target: res.RuleTarget(), Effect: r.plan.Effect}), nil
}

func execDenyText(res execcmd.Result, e execcmd.Effect, d execrules.Decision) string {
	if d.Rule == "" {
		return fmt.Sprintf("%s %s commands are denied by default in Settings (Studio MCP, Exec). %s", res.Binary, e, execNothingRan)
	}
	label := "target"
	if ent, ok := execcmd.Lookup(res.Binary); ok && ent.TargetLabel != "" {
		label = ent.TargetLabel
	}
	return fmt.Sprintf("%s %s on %s %s (%s) is denied by the exec rule %q. %s", res.Binary, res.Verb, label, res.RuleTarget(), e, d.Rule, execNothingRan)
}

func (r execRun) outside() (*mcp.CallToolResult, any, error) {
	s := r.s
	if u := s.cfg.Exec.Unknown; u != nil && u() == "deny" {
		return errResult("commands outside the exec list (" + execList() + ") are denied in Settings. " + execNothingRan)
	}
	pathVar := os.Getenv("PATH")
	bin, err := execcmd.LookPath(r.cmd.Argv[0], pathVar)
	if err != nil {
		return errResult(fmt.Sprintf("%q was not found on the PATH. %s", r.cmd.Argv[0], execNothingRan))
	}
	req := r.request(ApprovalRequest{
		ConnectionName: "Unclassified command", Kind: "exec", Statement: r.raw,
		Exec: &ApprovalExec{Plan: r.plan, Declared: r.declared},
	})
	if _, res := r.ask(req, true, nil); res != nil {
		return res, nil, nil
	}
	if !s.execEnabled() {
		return errResult(execOff + ". " + execNothingRan)
	}
	return r.spawn(bin, execcmd.MinimalEnv(pathVar, ""), false)
}

// spawn runs the one command under an op row and returns its capped output, held for review when asked.
func (r execRun) spawn(bin string, env []string, requested bool) (*mcp.CallToolResult, any, error) {
	var out execcmd.Output
	err := r.s.cfg.Exec.Recorder.Record(r.ctx, argvText(r.cmd.Argv), func(ctx context.Context) error {
		var rerr error
		if out, rerr = execcmd.Run(ctx, r.cmd, bin, r.dir(), env); rerr != nil {
			return rerr
		}
		if out.ExitCode != 0 {
			return errExecExit
		}
		return nil
	})
	if err != nil && !errors.Is(err, errExecExit) {
		if r.timeout > 0 && errors.Is(r.ctx.Err(), context.DeadlineExceeded) {
			return errResult(fmt.Sprintf("exec stopped after %s; the command may have partly run.", r.timeout))
		}
		return errResult("exec failed: " + err.Error())
	}
	if r.redact && out.ExitCode == 0 {
		red, rerr := execcmd.RedactSecrets(out.Stdout)
		if rerr != nil {
			return errResult("exec ran (exit 0), but its secret output could not be cleaned: " + rerr.Error() + ". Nothing is returned.")
		}
		out.Stdout = red
	}
	kr := keepResult{mask: noMask}
	body, tailCut := agentapi.TailLines(out.Stdout, agentapi.MaxScriptBodyBytes)
	if r.keeps != nil {
		kr = r.keep(body, argvText(r.cmd.Argv), "", out.ExitCode == 0, fmt.Sprintf("not kept: the command exited %d", out.ExitCode))
	}
	var selected *execcmd.SelectResult
	var selErr error
	if r.sel != nil && out.ExitCode == 0 {
		var res execcmd.SelectResult
		if res, selErr = execcmd.Select(r.ctx, r.sel, body, tailCut); selErr == nil {
			selected = &res
		}
	}
	exit := out.ExitCode
	d := execDelivery{
		kept: kr.staged, failedKeeps: kr.failed, keepSrc: kr.src, keepOrigin: kr.origin,
		meta: execReviewMeta{ExitCode: &exit},
		build: func(saved []keptSummary, failed []keptFailure) (*mcp.CallToolResult, any, error) {
			switch {
			case selErr != nil:
				return errResult(kr.mask("select failed: " + selErr.Error() + ". The command ran (exit 0); its output is not returned."))
			case selected != nil:
				zero := 0
				return selectResult(execSelected{SelectResult: *selected, ExitCode: &zero, Stderr: out.Stderr, TempSet: saved, TempNotSet: failed}, kr.mask)
			}
			text, cut := capUTF8(kr.mask(out.Stdout), execOutputMax)
			return jsonResult(execOutput{ExitCode: out.ExitCode, Stdout: text, Stderr: kr.mask(out.Stderr), Truncated: cut, TempSet: saved, TempNotSet: failed})
		},
	}
	if !r.plan.Outside {
		res := r.plan.Stages[0][0]
		d.held = execHeldCall(res, r.plan.Effect)
		d.review, d.reason = r.s.execReviewFor("kubectl", r.plan.Effect, agentapi.EnvInfo{}, requested)
		d.recheck = r.recheckExecHeld(d.held)
	}
	return r.deliver(d)
}

// keepNames are the kept variable names this call stores, shown on the card.
func (r execRun) keepNames() []string {
	if r.keeps == nil {
		return nil
	}
	return r.keeps.names
}

// execSelected is a filtered result; Status is the HTTP status (curl), ExitCode and Stderr come from kubectl.
type execSelected struct {
	execcmd.SelectResult
	Status     int                    `json:"status,omitempty"`
	ExitCode   *int                   `json:"exitCode,omitempty"`
	Stderr     string                 `json:"stderr,omitempty"`
	Inputs     []agentapi.InputStatus `json:"inputs,omitempty"`
	TempSet    []keptSummary          `json:"tempSet,omitempty"`
	TempNotSet []keptFailure          `json:"tempNotSet,omitempty"`
}

// selectResult encodes a filter result after masking it; mask runs on the whole JSON text.
func selectResult(v execSelected, mask func(string) string) (*mcp.CallToolResult, any, error) {
	b, err := json.Marshal(v)
	if err != nil {
		return errResult("select output could not be encoded; nothing was returned")
	}
	masked := mask(string(b))
	if !json.Valid([]byte(masked)) {
		return errResult("select output could not be masked; nothing was returned")
	}
	return textResult(masked)
}

// argvText joins argv for display and the op row, quoting a token that needs it.
func argvText(argv []string) string {
	parts := make([]string, len(argv))
	for i, a := range argv {
		parts[i] = a
		if a == "" || strings.ContainsFunc(a, func(r rune) bool {
			return !(r >= 'a' && r <= 'z' || r >= 'A' && r <= 'Z' || r >= '0' && r <= '9' || strings.ContainsRune("_@%+=:,./-", r))
		}) {
			parts[i] = strconv.Quote(a)
		}
	}
	return strings.Join(parts, " ")
}
