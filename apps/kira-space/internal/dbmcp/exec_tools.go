package dbmcp

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"slices"
	"strconv"
	"strings"
	"time"

	"github.com/itchyny/gojq"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execrules"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// ExecConfig backs the exec tool; nil on Config leaves it unregistered.
type ExecConfig struct {
	// Enabled is the user's switch (dbMcp.execTool), read fresh per call.
	Enabled func() bool
	// Unknown is dbMcp.execUnknown, read per call: "deny" refuses a command outside the subset
	// before any prompt, "allow" runs it unasked unless the caller sets confirm.
	Unknown func() string
	// Rules is the exec rule set, read per decision; an error makes every kubectl decision refuse;
	// nil means defaults.
	Rules func() (execrules.Set, error)
	// Review is dbMcp.execReview per tool and effect, read per call; nil sends every result.
	Review func() map[string]execcmd.ReviewClasses
	// Env is the PATH and kubeconfig kubectl runs with.
	Env func() execcmd.Env
	// DockerContexts maps each docker context to its endpoint host; nil skips the check.
	DockerContexts func() (map[string]string, error)
	// Recorder records every run as an op row of kind exec.
	Recorder execcmd.Recorder
	// TimeCapScale, when above zero, multiplies every time cap per call; flow tests shrink minutes
	// to milliseconds.
	TimeCapScale func() float64
	// Git runs git for task sessions; nil leaves git out. On for every task session regardless of
	// Enabled.
	Git GitExec
}

const (
	execOff        = "exec is turned off in Kira Space's Studio MCP settings"
	execNothingRan = "Nothing ran."
	execOutputMax  = 64 << 10
)

// errExecExit marks a non-zero exit in a recorded run, so the op row shows a failure.
var errExecExit = errors.New("command exited non-zero")

type execArgs struct {
	Command       string `json:"command"`
	Intent        string `json:"intent"`
	Effect        string `json:"effect"`
	EnvironmentID string `json:"environmentId,omitempty"`
	Select        string `json:"select,omitempty"`
	// Keep maps a kept variable name to a jq filter whose value is stored as a secret
	// ({{secret.NAME}}).
	Keep          map[string]string `json:"keep,omitempty"`
	OutsideSubset bool              `json:"outsideSubset,omitempty"`
	// Inputs are values only the user has (curl only), typed in the approval.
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
	// Stopped is "user" or "timeout" for an early end; Stdout is then what printed so far.
	Stopped string `json:"stopped,omitempty"`
	// TempSet and TempNotSet report what keep stored (never a value) and refused.
	TempSet    []keptSummary `json:"tempSet,omitempty"`
	TempNotSet []keptFailure `json:"tempNotSet,omitempty"`
	// Kira lists what Kira Space did around a git call: task rows moved, worktree adopted.
	Kira []string `json:"kira,omitempty"`
}

// execEnabled says whether exec is listed: wired and switched on.
func (s *Server) execEnabled() bool {
	e := s.cfg.Exec
	return e != nil && e.Enabled != nil && e.Enabled()
}

// gitExecOn says whether task sessions get git through exec.
func (s *Server) gitExecOn() bool {
	e := s.cfg.Exec
	return e != nil && e.Git != nil && s.cfg.Sessions != nil
}

// addExecTools registers exec; a session server lists git alone while exec is off or for a git
// scope.
func (s *Server) addExecTools(srv *mcp.Server, src llmprompts.Source, scope Scope) {
	grammar := execcmd.Grammar()
	gitOnly := scope == ScopeGit || !s.execEnabled()
	if gitOnly {
		grammar = execcmd.GrammarLine("git")
	}
	vars := map[string]any{"command": llmprompts.ExecVars{Grammar: grammar, Caps: execcmd.CapsText()}}
	sch := llmprompts.RequireNonEmpty(llmprompts.InputSchema[execArgs](src, llmprompts.DbmcpToolExec.ID(), vars), "command", "intent", "effect")
	if gitOnly {
		for _, k := range []string{"effect", "environmentId", "select", "keep", "outsideSubset", "inputs", "confirm", "review"} {
			delete(sch.Properties, k)
		}
	}
	if gitOnly {
		sch.Required = slices.DeleteFunc(sch.Required, func(k string) bool { return k == "effect" })
		// An old client still sends effect, and execArgFit refuses the other dropped fields.
		sch.AdditionalProperties = nil
	} else {
		sch.Properties["effect"].Enum = []any{string(execcmd.Read), string(execcmd.Write), string(execcmd.Destructive)}
	}
	mcp.AddTool(srv, &mcp.Tool{
		Name: "exec", Description: llmprompts.DbmcpToolExec.Text(src, llmprompts.NoVars{}), InputSchema: sch,
	}, withPanicRecovery(s, "exec", s.exec))
}

// declaredEffect is the effect a card shows: git ignores a declared one.
func declaredEffect(a execArgs, isGit bool) string {
	if isGit {
		return ""
	}
	return a.Effect
}

func (s *Server) exec(ctx context.Context, _ *mcp.CallToolRequest, a execArgs) (*mcp.CallToolResult, any, error) {
	run, isGit, refused := s.prepareExec(ctx, a)
	if refused != nil {
		return refused, nil, nil
	}
	switch {
	case isGit:
		return run.git()
	case run.plan.Outside:
		return run.outside()
	case run.plan.Stages[0][0].Curl != nil:
		return run.curl()
	}
	if res := run.plan.Stages[0][0]; res.Binary != "kubectl" {
		if e, ok := execcmd.Lookup(res.Binary); ok {
			return run.cli(e)
		}
	}
	return run.kubectl()
}

// refusal is errResult as the single value prepareExec returns.
func refusal(text string) *mcp.CallToolResult {
	res, _, _ := errResult(text)
	return res
}

func execCheckArgs(a execArgs) (intent, confirm string, refused *mcp.CallToolResult) {
	intent, msg := confirmText(a.Intent, execNothingRan)
	if msg != "" {
		return "", "", refusal(strings.Replace(msg, "confirm is", "intent is", 1))
	}
	if intent == "" {
		return "", "", refusal("intent is required: one sentence for the user. " + execNothingRan)
	}
	confirm, msg = confirmText(a.Confirm, execNothingRan)
	if msg != "" {
		return "", "", refusal(msg)
	}
	return intent, confirm, nil
}

// compileFilters compiles select and keep before any approval; nothing is the refusal's closing
// sentence.
func (s *Server) compileFilters(selectExpr string, keep map[string]string, nothing string) (*gojq.Code, *execKeep, *mcp.CallToolResult) {
	var sel *gojq.Code
	if selectExpr != "" {
		var err error
		if sel, err = execcmd.CompileSelect(selectExpr); err != nil {
			return nil, nil, refusal(err.Error() + ". " + nothing)
		}
	}
	if len(keep) == 0 {
		return sel, nil, nil
	}
	if s.cfg.Kept == nil {
		return nil, nil, refusal("keep needs the kept variable store, which is not available here. " + nothing)
	}
	keeps, err := compileKeep(keep)
	if err != nil {
		return nil, nil, refusal(err.Error() + ". " + nothing)
	}
	return sel, keeps, nil
}

// execClassify plans the command; an allowed escapable refusal falls back to the raw plan.
func execClassify(a execArgs, script execcmd.Script, declared execcmd.Effect, cwd string, isGit bool) (execcmd.Plan, *mcp.CallToolResult) {
	plan, err := execcmd.Classify(script, execcmd.RenderCtx{Worktree: cwd})
	if err == nil {
		if !isGit {
			if err := execcmd.CheckDeclared(plan, declared); err != nil {
				return plan, refusal(err.Error())
			}
		}
		return plan, nil
	}
	var r *execcmd.Refusal
	if isGit || !a.OutsideSubset || !errors.As(err, &r) || !r.Escapable {
		return plan, refusal(err.Error())
	}
	if plan, err = execcmd.Outside(script, a.Command); err != nil {
		return plan, refusal(err.Error())
	}
	return plan, nil
}

func writesFile(rs []execcmd.Redirect) bool {
	for _, r := range rs {
		if r.Op == ">" || r.Op == ">>" {
			return true
		}
	}
	return false
}

func execArgFit(a execArgs, plan execcmd.Plan, filtered, isGit bool) *mcp.CallToolResult {
	notCurl := plan.Outside || plan.Stages[0][0].Curl == nil
	switch {
	case isGit && (filtered || a.EnvironmentID != "" || a.Confirm != "" || a.Review || len(a.Inputs) > 0):
		return refusal("select, keep, environmentId, inputs, confirm and review do not apply to git. " + execNothingRan)
	case filtered && plan.Outside:
		return refusal("select and keep apply to commands in the exec list only. " + execNothingRan)
	case a.EnvironmentID != "" && notCurl:
		return refusal("environmentId applies to curl only. " + execNothingRan)
	case !plan.Outside && filtered && writesFile(plan.Stages[0][0].Redirs):
		return refusal("select and keep read the response, which a redirect takes. Drop the > or the filter. " + execNothingRan)
	case len(a.Inputs) > 0 && notCurl:
		return refusal("inputs apply to curl only. " + execNothingRan)
	case !plan.Outside && plan.Stages[0][0].Secrets && writesFile(plan.Stages[0][0].Redirs):
		// Redaction runs after the redirect write, so the file would hold raw values.
		return refusal("a redirect cannot take Secret output: it would hold unredacted values. Drop the > and read the redacted result. " + execNothingRan)
	}
	return nil
}

// prepareExec runs every check before a card: switches, arguments, grammar, filters,
// classification; non-nil ends the call.
func (s *Server) prepareExec(ctx context.Context, a execArgs) (run execRun, isGit bool, refused *mcp.CallToolResult) {
	id, inSession := SessionFrom(ctx)
	// Binaries but git need the exec switch and full scope; git needs a task session.
	othersOn := s.execEnabled() && id.Scope == ScopeFull
	gitOn := inSession && s.gitExecOn()
	if !othersOn && !gitOn {
		return run, false, refusal(execOff)
	}
	intent, confirm, refused := execCheckArgs(a)
	if refused != nil {
		return run, false, refused
	}
	origin := originFrom(ctx)
	script, err := execcmd.Parse(a.Command, origin.Cwd)
	if err != nil {
		return run, false, refusal(err.Error())
	}
	if len(script.Stages) > 0 && len(script.Stages[0]) > 0 {
		if msg := s.redirectRefusal(origin, script.Stages[0][0]); msg != "" {
			return run, false, refusal(msg)
		}
	}
	isGit = len(script.Stages) > 0 && len(script.Stages[0]) > 0 && script.Stages[0][0].Argv[0] == "git"
	switch {
	case isGit && !gitOn:
		return run, isGit, refusal("git runs only in a Kira Space task session. " + execNothingRan)
	case !isGit && !othersOn:
		return run, isGit, refusal("exec in this session runs git only. " + execNothingRan)
	}
	sel, keeps, refused := s.compileFilters(a.Select, a.Keep, execNothingRan)
	if refused != nil {
		return run, isGit, refused
	}
	filtered := sel != nil || keeps != nil
	if filtered {
		if argv, ok := execcmd.WithJSONOutput(script.Stages[0][0].Argv); ok {
			script.Stages[0][0].Argv = argv
		}
	}
	cmd := script.Stages[0][0]
	plan, refused := execClassify(a, script, execcmd.Effect(a.Effect), origin.Cwd, isGit)
	if refused == nil {
		refused = execArgFit(a, plan, filtered, isGit)
	}
	if refused != nil {
		return run, isGit, refused
	}
	var redact bool
	if len(plan.Stages) > 0 && plan.Stages[0][0].Secrets {
		cmd.Argv, redact = execcmd.SecretOutput(cmd.Argv, filtered)
		plan.Stages[0][0].Argv = cmd.Argv
	}
	run = execRun{redact: redact, s: s, ctx: ctx, plan: plan, cmd: cmd, intent: intent, declared: declaredEffect(a, isGit), origin: origin, raw: a.Command, environmentID: a.EnvironmentID, inputs: a.Inputs, confirm: confirm, review: a.Review, sel: sel, selectExpr: a.Select, keeps: keeps}
	return run, isGit, nil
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
	// inputs are the curl values the user types in the approval.
	inputs []string
	// confirm is the agent's reason to ask despite allow rules; review its request to see output.
	confirm string
	review  bool
	// redact cleans Secret values out of the JSON output before anything reads it.
	redact bool
}

// note is the op row text: binary, target and masked argv, under the binding cap.
func (r execRun) note() execcmd.OpNote {
	n := execcmd.OpNote{Binary: "outside", Command: argvText(r.cmd.Argv), Source: "MCP exec", TaskID: r.origin.TaskID}
	argv := r.cmd.Argv
	if !r.plan.Outside {
		res := r.plan.Stages[0][0]
		n.Binary, n.Target, argv = res.Binary, res.RuleTarget(), res.Argv
	} else if _, ok := execcmd.Lookup(argv[0]); ok {
		n.Binary = argv[0]
	}
	n.Cap = r.s.execCap(argv)
	return n
}

// execCap is the time cap of a run, scaled for tests.
func (s *Server) execCap(argv []string) execcmd.Cap {
	c := execcmd.CapFor(argv)
	if e := s.cfg.Exec; e != nil && e.TimeCapScale != nil {
		if k := e.TimeCapScale(); k > 0 {
			c.Limit = time.Duration(float64(c.Limit) * k)
		}
	}
	return c
}

func (r execRun) request(base ApprovalRequest) ApprovalRequest {
	base.Subject, base.Class = door.ApprovalExecRun, adapters.ClassUnknown
	base.AgentNote, base.Origin = r.intent, r.origin
	base.Reason = ApprovalReasonPermission
	return base
}

// execAnswer is an approved card's reply: the review tick and typed values.
type execAnswer struct {
	requested bool
	supplied  SuppliedInputs
}

// ask raises the card, non-nil ends the call; a kept variable in uses leaving the store ends the
// wait.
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
	res, _, _ := approvalOutcomeError(outcome, "exec "+r.plan.Title())
	return execAnswer{}, res
}

func (r execRun) dir() string {
	if r.origin.Cwd != "" {
		return r.origin.Cwd
	}
	return os.TempDir()
}

func (r execRun) kubectl() (*mcp.CallToolResult, any, error) {
	res := r.plan.Stages[0][0]
	var env execcmd.Env
	return r.runGated(gatedCLI{
		binary: "kubectl",
		path: func() string {
			env = r.s.cfg.Exec.Env()
			return env.Path
		},
		env:       func(string) []string { return execcmd.MinimalEnv(env.Path, env.Kubeconfig) },
		missing:   "E_KUBECTL_MISSING: kubectl was not found on the PATH Kira uses for Kubernetes. " + execNothingRan,
		name:      res.Context,
		kind:      "kubernetes",
		reviewKey: "kubectl",
	})
}

// gatedCLI is what runGated needs from one rule-gated CLI: lookup, card text and spawn env.
type gatedCLI struct {
	binary string
	// path runs once, after the first decide.
	path func() string
	// env builds the spawn environment from path.
	env     func(path string) []string
	missing string
	// name, kind and server fill the approval card; server may be empty.
	name, kind, server string
	reviewKey          string
	// recheck runs after the wait, before the second decide; non-empty refuses. May be nil.
	recheck func() string
}

// runGated decides, looks the binary up, asks when policy or confirm says so, re-decides after the
// wait and spawns.
func (r execRun) runGated(g gatedCLI) (*mcp.CallToolResult, any, error) {
	s := r.s
	res := r.plan.Stages[0][0]
	d, msg := r.decideOrDeny(res)
	if msg != "" {
		return errResult(msg)
	}
	path := g.path()
	bin, lerr := execcmd.LookPath(g.binary, path)
	if lerr != nil {
		return errResult(g.missing)
	}
	requested := r.review
	if policyAsks := r.plan.Prompt || d.Action != execcmd.Allow; policyAsks || r.confirm != "" {
		req := r.request(ApprovalRequest{
			ConnectionName: g.name, Kind: g.kind, Statement: argvText(res.Argv),
			Exec:        &ApprovalExec{Plan: r.plan, Declared: r.declared, Server: g.server, Select: r.selectExpr, Keeps: r.keepNames()},
			OfferReview: true, ReviewOn: s.execReviewSetting(g.reviewKey, r.plan.Effect, agentapi.EnvInfo{}),
		})
		ans, out := r.ask(req, policyAsks, nil)
		if out != nil {
			return out, nil, nil
		}
		requested = requested || ans.requested
		// The wait can be long: a switch, context or rule changed meanwhile wins.
		if !s.execEnabled() {
			return errResult(execOff + ". " + execNothingRan)
		}
		if g.recheck != nil {
			if msg := g.recheck(); msg != "" {
				return errResult(msg)
			}
		}
		if _, msg := r.decideOrDeny(res); msg != "" {
			return errResult(msg)
		}
	}
	return r.spawn(bin, g.env(path), requested)
}

func execList() string {
	entries := execcmd.Entries()
	names := make([]string, 0, len(entries))
	for _, e := range entries {
		names = append(names, e.Binary)
	}
	return strings.Join(names, ", ")
}

func (r execRun) ruleSet() (execrules.Set, error) {
	var set execrules.Set
	if f := r.s.cfg.Exec.Rules; f != nil {
		var err error
		if set, err = f(); err != nil {
			return set, errors.New("the exec rules in Settings could not be read; ask the user to replace them. " + execNothingRan)
		}
	}
	return set, nil
}

// decide judges one kubectl command against the current exec rules.
func (r execRun) decide(res execcmd.Result) (execrules.Decision, error) {
	set, err := r.ruleSet()
	if err != nil {
		return execrules.Decision{}, err
	}
	return set.Decide(execrules.Request{Tool: res.Binary, Verb: res.Verb, Target: res.RuleTarget(), Effect: r.plan.Effect}), nil
}

// decideOrDeny judges res against the rules; the text is the refusal, empty to go on.
func (r execRun) decideOrDeny(res execcmd.Result) (execrules.Decision, string) {
	d, err := r.decide(res)
	if err != nil {
		return d, err.Error()
	}
	if d.Action == execcmd.Deny {
		return d, execDenyText(res, r.plan.Effect, d)
	}
	return d, ""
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

// outsideGate applies the owner's deny rules and docker context check to a raw command; approval
// never overrides either.
func (r execRun) outsideGate() string {
	tool := r.cmd.Argv[0]
	if _, ok := execcmd.Lookup(tool); !ok {
		return ""
	}
	set, err := r.ruleSet()
	if err != nil {
		return err.Error()
	}
	verb, target, known := execcmd.OutsideProbe(r.cmd.Argv)
	if known && tool == "docker" {
		if _, msg := r.dockerContext(execcmd.Result{Binary: tool, Context: target}); msg != "" {
			return msg
		}
	}
	d, denied := set.DeniesOutside(tool, verb, target, known)
	switch {
	case !denied:
		return ""
	case d.Rule == "":
		return fmt.Sprintf("%s destructive commands are denied by default in Settings (Studio MCP, Exec); a raw command counts as destructive. %s", tool, execNothingRan)
	case known:
		return fmt.Sprintf("%s on %s is denied by the exec rule %q; a raw command is judged by the rules too. %s", tool, target, d.Rule, execNothingRan)
	}
	resend := "Resend it in the exec list form with its target flag."
	if tool == "curl" {
		resend = "Resend it in the exec list form."
	}
	return fmt.Sprintf("%s is denied by the exec rule %q, and the target of this raw command cannot be read, so the rule cannot clear it. %s %s", tool, d.Rule, resend, execNothingRan)
}

func (r execRun) outside() (*mcp.CallToolResult, any, error) {
	s := r.s
	unknown := string(execcmd.Ask)
	if u := s.cfg.Exec.Unknown; u != nil {
		unknown = u()
	}
	if unknown == string(execcmd.Deny) {
		return errResult("commands outside the exec list (" + execList() + ") are denied in Settings. " + execNothingRan)
	}
	if msg := r.outsideGate(); msg != "" {
		return errResult(msg)
	}
	pathVar := s.cfg.Exec.Env().Path
	bin, err := execcmd.LookPath(r.cmd.Argv[0], pathVar)
	if err != nil {
		return errResult(fmt.Sprintf("%q was not found on the PATH. %s", r.cmd.Argv[0], execNothingRan))
	}
	if unknown != string(execcmd.Allow) || r.confirm != "" {
		req := r.request(ApprovalRequest{
			ConnectionName: "Unclassified command", Kind: "exec", Statement: r.raw,
			Exec: &ApprovalExec{Plan: r.plan, Declared: r.declared},
		})
		if _, res := r.ask(req, unknown != string(execcmd.Allow), nil); res != nil {
			return res, nil, nil
		}
		if !s.execEnabled() {
			return errResult(execOff + ". " + execNothingRan)
		}
		// The wait can be long: a rule or context changed meanwhile wins.
		if msg := r.outsideGate(); msg != "" {
			return errResult(msg)
		}
	}
	return r.spawn(bin, execcmd.MinimalEnv(pathVar, ""), false)
}

// spawn runs the command under an op row, returning capped output, held for review when asked.
func (r execRun) spawn(bin string, env []string, requested bool) (*mcp.CallToolResult, any, error) {
	// The wait for approval let the agent swap a checked path for a link or other content.
	if !r.plan.Outside && len(r.plan.Stages) > 0 && len(r.plan.Stages[0]) > 0 {
		if err := execcmd.VerifyFiles(r.origin.Cwd, r.plan.Stages[0][0].Files); err != nil {
			return errResult(err.Error())
		}
	}
	var out execcmd.Output
	note, started := r.note(), time.Now()
	err := r.s.cfg.Exec.Recorder.Record(r.ctx, note, func(ctx context.Context) error {
		var rerr error
		if out, rerr = execcmd.Run(ctx, r.cmd, bin, r.dir(), env); rerr != nil {
			return rerr
		}
		if rerr = execcmd.CheckRedirect(r.cmd, out); rerr != nil {
			return fmt.Errorf("the command ran (exit %d), but its output was not written: %w", out.ExitCode, rerr)
		}
		if out.ExitCode != 0 {
			return errExecExit
		}
		return nil
	})
	if err != nil && !errors.Is(err, errExecExit) {
		if res, ok := r.stoppedResult(err, time.Since(started), note.Cap, r.stoppedOutput(out)); ok {
			return res, nil, nil
		}
		return errResult("exec failed: " + err.Error())
	}
	// A `> FILE` takes stdout only once the result may be delivered; a held or denied review never
	// writes.
	var write func() error
	if len(r.cmd.Redirects) > 0 {
		taken := out
		out.Stdout = ""
		write = func() error { _, werr := execcmd.ApplyRedirect(r.cmd, taken); return werr }
	}
	if r.redact && strings.TrimSpace(out.Stdout) != "" {
		// Every exit code: a partial failure still prints the Secrets it found.
		red, rerr := execcmd.RedactSecrets(out.Stdout)
		switch {
		case rerr == nil:
			out.Stdout = red
		case out.ExitCode != 0:
			out.Stdout = ""
			out.Stderr = strings.TrimSpace(out.Stderr + "\n[stdout withheld: it held secret values and could not be cleaned]")
		default:
			return errResult("exec ran (exit 0), but its secret output could not be cleaned: " + rerr.Error() + ". Nothing is returned.")
		}
	}
	kr := keepResult{mask: noMask}
	body, tailCut := agentapi.TailLines(out.Stdout, agentapi.MaxScriptBodyBytes)
	tailCut = tailCut || out.Truncated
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
		meta: execReviewMeta{ExitCode: &exit}, write: write,
		build: func(saved []keptSummary, failed []keptFailure) (*mcp.CallToolResult, any, error) {
			switch {
			case selErr != nil:
				return errResult(kr.mask("select failed: " + selErr.Error() + ". The command ran (exit 0); its output is not returned."))
			case selected != nil:
				zero := 0
				return selectResult(execSelected{SelectResult: *selected, ExitCode: &zero, Stderr: out.Stderr, TempSet: saved, TempNotSet: failed}, kr.mask)
			}
			text, cut := capUTF8(kr.mask(out.Stdout), execOutputMax)
			return jsonResult(execOutput{ExitCode: out.ExitCode, Stdout: text, Stderr: kr.mask(out.Stderr), Truncated: cut || out.Truncated, TempSet: saved, TempNotSet: failed})
		},
	}
	if !r.plan.Outside {
		res := r.plan.Stages[0][0]
		d.held = execHeldCall(res, r.plan.Effect)
		d.review, d.reason = r.s.execReviewFor(res.Binary, r.plan.Effect, agentapi.EnvInfo{}, requested)
		d.recheck = r.recheckExecHeld(d.held)
	}
	return r.deliver(d)
}

// stoppedOutput returns the last execOutputMax bytes a stopped run printed, none for secret-bearing
// runs.
func (r execRun) stoppedOutput(out execcmd.Output) execOutput {
	if r.redact {
		return execOutput{}
	}
	tail, cut := agentapi.TailLines(out.Stdout, execOutputMax)
	return execOutput{Stdout: tail, Stderr: out.Stderr, Truncated: cut || out.Truncated}
}

func (r execRun) keepNames() []string {
	if r.keeps == nil {
		return nil
	}
	return r.keeps.names
}

// execSelected is a filtered result; Status is HTTP (curl), ExitCode and Stderr come from kubectl.
type execSelected struct {
	execcmd.SelectResult
	Status     int                    `json:"status,omitempty"`
	ExitCode   *int                   `json:"exitCode,omitempty"`
	Stderr     string                 `json:"stderr,omitempty"`
	Inputs     []agentapi.InputStatus `json:"inputs,omitempty"`
	TempSet    []keptSummary          `json:"tempSet,omitempty"`
	TempNotSet []keptFailure          `json:"tempNotSet,omitempty"`
}

// selectResult encodes a filter result after masking the whole JSON text.
func selectResult(v any, mask func(string) string) (*mcp.CallToolResult, any, error) {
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

// argvText joins argv for display, quoting tokens that need it.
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
