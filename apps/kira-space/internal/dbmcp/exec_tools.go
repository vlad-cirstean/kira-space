package dbmcp

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"os"
	"strconv"
	"strings"

	"github.com/itchyny/gojq"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapters"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentapi"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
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
	// KubeEnv is the PATH and kubeconfig kubectl runs with: the kube module's own.
	KubeEnv func() kubernetes.Env
	// Kubectl records a kubectl run as an op row of kind kubernetes; Other records any other binary (kind exec).
	Kubectl, Other kubernetes.Recorder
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
	OutsideSubset bool   `json:"outsideSubset,omitempty"`
}

type execOutput struct {
	ExitCode  int    `json:"exitCode"`
	Stdout    string `json:"stdout"`
	Stderr    string `json:"stderr,omitempty"`
	Truncated bool   `json:"truncated,omitempty"`
}

// execEnabled says whether exec is listed: wired, switched on, and at least one backend to run on.
func (s *Server) execEnabled() bool {
	e := s.cfg.Exec
	return e != nil && e.Enabled != nil && e.Enabled() && (s.cfg.Kube != nil || s.cfg.API != nil)
}

// addExecTools registers exec; the grammar in its command argument is generated from the renderer tables.
func (s *Server) addExecTools(srv *mcp.Server, src llmprompts.Source) {
	vars := map[string]any{"command": llmprompts.ExecVars{Grammar: execcmd.Grammar()}}
	sch := llmprompts.RequireNonEmpty(llmprompts.InputSchema[execArgs](src, llmprompts.DbmcpToolExec.ID(), vars), "command", "intent", "effect")
	sch.Properties["effect"].Enum = []any{string(execcmd.Read), string(execcmd.Write), string(execcmd.Destructive)}
	mcp.AddTool(srv, &mcp.Tool{
		Name: "exec", Description: llmprompts.DbmcpToolExec.Text(src, llmprompts.NoVars{}), InputSchema: sch,
	}, withPanicRecovery(s, "exec", s.exec))
}

func (s *Server) exec(ctx context.Context, _ *mcp.CallToolRequest, a execArgs) (*mcp.CallToolResult, any, error) {
	if !s.execEnabled() {
		return errResult(execOff)
	}
	intent, msg := confirmText(a.Intent, execNothingRan)
	if msg != "" {
		return errResult(strings.Replace(msg, "confirm is", "intent is", 1))
	}
	if intent == "" {
		return errResult("intent is required: one sentence for the user. " + execNothingRan)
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
	if len(script.Stages) != 1 || len(script.Stages[0]) != 1 {
		return errResult("exec refused: pipes and && are not supported yet; send one command per call. " + execNothingRan)
	}
	var sel *gojq.Code
	if a.Select != "" {
		if sel, err = execcmd.CompileSelect(a.Select); err != nil {
			return errResult(err.Error() + ". " + execNothingRan)
		}
		if argv, ok := execcmd.WithJSONOutput(script.Stages[0][0].Argv); ok {
			script.Stages[0][0].Argv = argv
		}
	}
	cmd := script.Stages[0][0]
	plan, err := execcmd.Classify(script, execcmd.RenderCtx{Worktree: origin.Cwd})
	if err != nil {
		var r *execcmd.Refusal
		if !a.OutsideSubset || !errors.As(err, &r) || !r.Escapable {
			return errResult(err.Error())
		}
		if plan, err = execcmd.Outside(script, a.Command); err != nil {
			return errResult(err.Error())
		}
	} else if err := execcmd.CheckDeclared(plan, declared); err != nil {
		return errResult(err.Error())
	}
	if sel != nil && plan.Outside {
		return errResult("select applies to kubectl and curl only. " + execNothingRan)
	}
	if a.EnvironmentID != "" && (plan.Outside || plan.Stages[0][0].Curl == nil) {
		return errResult("environmentId applies to curl only. " + execNothingRan)
	}
	run := execRun{s: s, ctx: ctx, plan: plan, cmd: cmd, intent: intent, declared: a.Effect, origin: origin, raw: a.Command, environmentID: a.EnvironmentID, sel: sel, selectExpr: a.Select}
	switch {
	case plan.Outside:
		return run.outside()
	case plan.Stages[0][0].Curl != nil:
		return run.curl()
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
}

func (r execRun) request(base ApprovalRequest) ApprovalRequest {
	base.Subject, base.Class = approvals.KindExecRun, adapters.ClassUnknown
	base.AgentNote, base.Origin = r.intent, r.origin
	base.Reason = ApprovalReasonPermission
	return base
}

// ask raises the card; a non-nil result ends the call.
func (r execRun) ask(req ApprovalRequest) *mcp.CallToolResult {
	outcome, _ := r.s.cfg.Approvals.RequestChoice(r.ctx, req)
	if outcome == ApprovalApproved {
		return nil
	}
	res, _, _ := approvalOutcomeError(outcome, "exec "+r.plan.Summary)
	return res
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
	if s.cfg.Kube == nil {
		return errResult("kubectl needs the Kubernetes module, which is not available here. " + execNothingRan)
	}
	res := r.plan.Stages[0][0]
	c, found, exposed, err := s.execCluster(r.ctx, res.Context)
	if err != nil {
		return toolError(err)
	}
	if !found {
		return errResult(fmt.Sprintf("no cluster with kube context %q exposed to MCP; exposed: %s. %s", res.Context, strings.Join(exposed, ", "), execNothingRan))
	}
	level := execLevel(c.Mcp.Exec, r.plan.Effect)
	if level == "deny" {
		return errResult(execDenyText(c.Context, r.plan.Effect))
	}
	env := s.cfg.Exec.KubeEnv()
	bin, lerr := execcmd.LookPath("kubectl", env.Path)
	if lerr != nil {
		return errResult("E_KUBECTL_MISSING: kubectl was not found on the PATH Kira uses for Kubernetes. " + execNothingRan)
	}
	// The cluster's level for this effect decides; a kubectl exec subcommand always asks.
	if r.plan.Prompt || level != "allow" {
		req := r.request(ApprovalRequest{
			ConnectionID: c.ID, ConnectionName: c.Context, Kind: "kubernetes", Statement: argvText(res.Argv),
			Exec: &ApprovalExec{Plan: r.plan, Declared: r.declared, Server: c.Server, Select: r.selectExpr},
		})
		if res := r.ask(req); res != nil {
			return res, nil, nil
		}
		// The wait can be long: a switch, cluster or level changed meanwhile wins.
		if !s.execEnabled() {
			return errResult(execOff + ". " + execNothingRan)
		}
		now, still, _, err := s.execCluster(r.ctx, res.Context)
		if err != nil || !still {
			return errResult(fmt.Sprintf("the cluster %q was turned off while the request waited. %s", res.Context, execNothingRan))
		}
		if execLevel(now.Mcp.Exec, r.plan.Effect) == "deny" {
			return errResult(execDenyText(now.Context, r.plan.Effect))
		}
	}
	return r.spawn(s.cfg.Exec.Kubectl, bin, execcmd.MinimalEnv(env.Path, env.Kubeconfig))
}

// execLevel is a cluster's level for one effect.
func execLevel(l kubernetes.ExecLevels, e execcmd.Effect) string {
	switch e {
	case execcmd.Read:
		return l.Read
	case execcmd.Write:
		return l.Write
	}
	return l.Destructive
}

func execDenyText(cluster string, e execcmd.Effect) string {
	return fmt.Sprintf("cluster %s denies %s commands through exec. %s", cluster, e, execNothingRan)
}

func (r execRun) outside() (*mcp.CallToolResult, any, error) {
	s := r.s
	if u := s.cfg.Exec.Unknown; u != nil && u() == "deny" {
		return errResult("commands outside the kubectl and curl subset are denied in Settings. " + execNothingRan)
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
	if res := r.ask(req); res != nil {
		return res, nil, nil
	}
	if !s.execEnabled() {
		return errResult(execOff + ". " + execNothingRan)
	}
	return r.spawn(s.cfg.Exec.Other, bin, execcmd.MinimalEnv(pathVar, ""))
}

// spawn runs the one command under an op row and returns its capped output.
func (r execRun) spawn(rec kubernetes.Recorder, bin string, env []string) (*mcp.CallToolResult, any, error) {
	var out execcmd.Output
	err := rec.Record(r.ctx, argvText(r.cmd.Argv), func(ctx context.Context, _ *kubernetes.OpNote) error {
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
		return errResult("exec failed: " + err.Error())
	}
	if r.sel != nil && out.ExitCode == 0 {
		return r.selected(out)
	}
	text, cut := capUTF8(out.Stdout, execOutputMax)
	return jsonResult(execOutput{ExitCode: out.ExitCode, Stdout: text, Stderr: out.Stderr, Truncated: cut})
}

// execSelected is a filtered result; Status is the HTTP status (curl), ExitCode and Stderr come from kubectl.
type execSelected struct {
	execcmd.SelectResult
	Status   int    `json:"status,omitempty"`
	ExitCode *int   `json:"exitCode,omitempty"`
	Stderr   string `json:"stderr,omitempty"`
}

// selected filters kubectl's stdout: its last 2 MiB of lines, then the filter.
func (r execRun) selected(out execcmd.Output) (*mcp.CallToolResult, any, error) {
	body, cut := agentapi.TailLines(out.Stdout, agentapi.MaxScriptBodyBytes)
	res, err := execcmd.Select(r.ctx, r.sel, body, cut)
	if err != nil {
		return errResult("select failed: " + err.Error() + ". The command ran (exit 0); its output is not returned.")
	}
	zero := out.ExitCode
	return selectResult(execSelected{SelectResult: res, ExitCode: &zero, Stderr: out.Stderr}, func(s string) string { return s })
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

func (r execRun) curl() (*mcp.CallToolResult, any, error) {
	s := r.s
	if s.cfg.API == nil {
		return errResult("curl needs the API service, which is not available here. " + execNothingRan)
	}
	cr := r.plan.Stages[0][0].Curl
	in := agentapi.Input{EnvironmentID: r.environmentID, Method: cr.Method, URL: cr.URL, Body: cr.Body, Scope: keptScope(r.ctx)}
	hasType := false
	for _, h := range cr.Headers {
		in.Headers = append(in.Headers, agentapi.NameValue{Name: h.Name, Value: h.Value})
		hasType = hasType || strings.EqualFold(h.Name, "content-type")
	}
	if cr.Body != "" && !hasType {
		in.ContentType = "application/json"
	}
	if r.sel != nil {
		in.ScriptBodyBytes, in.TailCap = agentapi.MaxScriptBodyBytes, true
	}
	ap, err := s.cfg.API.Plan(in)
	if err != nil {
		return errResult(err.Error())
	}
	if needsAPIApproval(s.apiSettings(), ap) || ap.MissingInputs() > 0 {
		req := r.request(ApprovalRequest{
			ConnectionName: ap.Host, Kind: "http", Statement: ap.Method + " " + ap.URL,
			Exec: &ApprovalExec{Plan: r.plan, Declared: r.declared, API: &ap, Select: r.selectExpr},
		})
		if res := r.ask(req); res != nil {
			return res, nil, nil
		}
		if !s.execEnabled() {
			return errResult(execOff + ". " + execNothingRan)
		}
	}
	raw, err := s.cfg.API.Send(r.ctx, in, &ap)
	if err != nil {
		return errResult(err.Error())
	}
	if r.sel == nil {
		return apiAgentResult(nil, apiOutcome{Raw: raw}, nil, nil, nil)
	}
	if raw.Binary {
		return errResult(s.maskText(raw, fmt.Sprintf("select needs a text response; this one is binary. The request was sent (HTTP %d).", raw.Status)))
	}
	res, err := execcmd.Select(r.ctx, r.sel, raw.Body, raw.Truncated)
	if err != nil {
		return errResult(s.maskText(raw, fmt.Sprintf("select failed: %s. The request was sent (HTTP %d); its response is not returned.", err, raw.Status)))
	}
	return selectResult(execSelected{SelectResult: res, Status: raw.Status}, func(t string) string { return s.maskText(raw, t) })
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
