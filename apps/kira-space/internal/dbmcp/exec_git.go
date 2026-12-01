package dbmcp

import (
	"context"
	"errors"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/kubernetes"
	"github.com/modelcontextprotocol/go-sdk/mcp"
)

// GitPlan is what a git call resolved to before anything runs: the registered repo the rules judge it by
// and the folder it runs in.
type GitPlan struct {
	Repo string // nickname: the exec rule target
	Dir  string
}

// GitOutcome is a finished git call. Notes say what Kira Space did around it (rows moved, worktree adopted).
type GitOutcome struct {
	Stdout, Stderr string
	ExitCode       int
	Notes          []string
}

// GitExec runs git for task sessions; ade.TaskBoard implements it. dbmcp cannot import ade.
type GitExec interface {
	// PlanGit resolves and refuses before anything runs: a folder of the task, a command the task may run there.
	PlanGit(ctx context.Context, o ApprovalOrigin, argv []string) (GitPlan, error)
	// RunGit plans again under the repo lock, runs git, then reconciles the task's rows with the result.
	RunGit(ctx context.Context, o ApprovalOrigin, argv []string) (GitOutcome, error)
}

// LateGit is a GitExec bound after the server exists: the task board is built after the DB MCP module.
type LateGit struct {
	mu sync.RWMutex
	g  GitExec
}

// Bind sets the implementation.
func (l *LateGit) Bind(g GitExec) {
	l.mu.Lock()
	defer l.mu.Unlock()
	l.g = g
}

var errGitNotReady = errors.New("git is not ready yet")

func (l *LateGit) get() (GitExec, error) {
	l.mu.RLock()
	defer l.mu.RUnlock()
	if l.g == nil {
		return nil, errGitNotReady
	}
	return l.g, nil
}

// PlanGit implements GitExec.
func (l *LateGit) PlanGit(ctx context.Context, o ApprovalOrigin, argv []string) (GitPlan, error) {
	g, err := l.get()
	if err != nil {
		return GitPlan{}, err
	}
	return g.PlanGit(ctx, o, argv)
}

// RunGit implements GitExec.
func (l *LateGit) RunGit(ctx context.Context, o ApprovalOrigin, argv []string) (GitOutcome, error) {
	g, err := l.get()
	if err != nil {
		return GitOutcome{}, err
	}
	return g.RunGit(ctx, o, argv)
}

// git runs one classified git command: Kira Space plans it against the task, the rules decide, and Kira
// Space runs and reconciles it. A refusal is final (nothing ran); a deny, ask or allow follows the exec rules.
func (r execRun) git() (*mcp.CallToolResult, any, error) {
	s := r.s
	e := s.cfg.Exec
	if r.origin.TaskID == "" {
		return errResult("git runs only in a Kira Space task session. " + execNothingRan)
	}
	argv := r.plan.Stages[0][0].Argv
	gp, err := e.Git.PlanGit(r.ctx, r.origin, argv)
	if err != nil {
		return errResult(err.Error() + " " + execNothingRan)
	}
	stage := &r.plan.Stages[0][0]
	stage.Repo = gp.Repo
	stage.Details = append([]execcmd.Detail{{Label: "Repository", Value: gp.Repo}, {Label: "Folder", Value: gp.Dir}}, stage.Details...)
	res := *stage
	d, err := r.decide(res)
	if err != nil {
		return errResult(err.Error())
	}
	if d.Action == execcmd.Deny {
		return errResult(execDenyText(res, r.plan.Effect, d))
	}
	if r.plan.Prompt || d.Action != execcmd.Allow {
		req := r.request(ApprovalRequest{
			ConnectionName: gp.Repo, Kind: "git", Statement: argvText(res.Argv),
			Exec: &ApprovalExec{Plan: r.plan, Declared: r.declared, Server: gp.Dir},
		})
		if out := r.ask(req); out != nil {
			return out, nil, nil
		}
		// The wait can be long: a rule changed meanwhile wins.
		d, err := r.decide(res)
		if err != nil {
			return errResult(err.Error())
		}
		if d.Action == execcmd.Deny {
			return errResult(execDenyText(res, r.plan.Effect, d))
		}
	}
	ctx := r.ctx
	if ent, ok := execcmd.Lookup("git"); ok && ent.Timeout > 0 {
		var cancel context.CancelFunc
		ctx, cancel = context.WithTimeout(ctx, ent.Timeout)
		defer cancel()
	}
	var out GitOutcome
	err = e.Other.Record(ctx, argvText(argv), func(ctx context.Context, _ *kubernetes.OpNote) error {
		var rerr error
		if out, rerr = e.Git.RunGit(ctx, r.origin, argv); rerr != nil {
			return rerr
		}
		if out.ExitCode != 0 {
			return errExecExit
		}
		return nil
	})
	if err != nil && !errors.Is(err, errExecExit) {
		if errors.Is(ctx.Err(), context.DeadlineExceeded) {
			return errResult("git stopped after its time limit; the command may have partly run.")
		}
		return errResult("git failed: " + err.Error())
	}
	text, cut := capUTF8(out.Stdout, execOutputMax)
	return jsonResult(execOutput{ExitCode: out.ExitCode, Stdout: text, Stderr: out.Stderr, Truncated: cut, Kira: out.Notes})
}

