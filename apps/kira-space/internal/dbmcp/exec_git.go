package dbmcp

import (
	"context"
	"errors"
	"fmt"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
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
	// Truncated says Stdout is the last part of a longer stream.
	Truncated bool
}

// GitExec runs git for task sessions; ade.TaskBoard implements it. dbmcp cannot import ade.
type GitExec interface {
	// PlanGit resolves and refuses before anything runs: a folder of the task, a command the task may run there.
	PlanGit(ctx context.Context, o ApprovalOrigin, argv []string) (GitPlan, error)
	// RunGit plans again under the repo lock, runs git, then reconciles the task's rows with the result.
	RunGit(ctx context.Context, o ApprovalOrigin, argv []string) (GitOutcome, error)
	// ProtectedFiles are the absolute paths of Kira-owned files of the session's task: the sandbox denies
	// the agent writes there, so a redirect must not reach them either.
	ProtectedFiles(o ApprovalOrigin) []string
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

// ProtectedFiles implements GitExec.
func (l *LateGit) ProtectedFiles(o ApprovalOrigin) []string {
	g, err := l.get()
	if err != nil {
		return nil
	}
	return g.ProtectedFiles(o)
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
	res := *stage
	d, err := r.decide(res)
	if err != nil {
		return errResult(err.Error())
	}
	if d.Action == execcmd.Deny {
		return errResult(execDenyText(res, r.plan.Effect, d))
	}
	if policyAsks := r.plan.Prompt || d.Action != execcmd.Allow; policyAsks || r.confirm != "" {
		req := r.request(ApprovalRequest{
			ConnectionName: gp.Repo, Kind: "git", Statement: argvText(res.Argv),
			Exec: &ApprovalExec{Plan: r.plan, Declared: r.declared, Server: gp.Dir},
		})
		if _, out := r.ask(req, policyAsks, nil); out != nil {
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
	var out GitOutcome
	note := execcmd.OpNote{Binary: "git", Target: gp.Repo, Command: argvText(argv), Source: "MCP exec", TaskID: r.origin.TaskID, Cap: s.execCap(argv)}
	started := time.Now()
	err = e.Recorder.Record(r.ctx, note, func(ctx context.Context) error {
		var rerr error
		out, rerr = e.Git.RunGit(ctx, r.origin, argv)
		if ctx.Err() != nil {
			// A killed git reports an exit code, not an error.
			return context.Cause(ctx)
		}
		if rerr != nil {
			return rerr
		}
		// A `> FILE` takes stdout the same way every exec path does, whatever the exit code.
		taken, rerr := execcmd.ApplyRedirect(r.cmd, execcmd.Output{Stdout: out.Stdout, Truncated: out.Truncated})
		if rerr != nil {
			return fmt.Errorf("git ran (exit %d), but its output was not written: %w", out.ExitCode, rerr)
		}
		out.Stdout = taken.Stdout
		if out.ExitCode != 0 {
			return errExecExit
		}
		return nil
	})
	if err != nil && !errors.Is(err, errExecExit) {
		if res, ok := r.stoppedResult(err, time.Since(started), note.Cap, execOutput{Stdout: out.Stdout, Stderr: out.Stderr}); ok {
			return res, nil, nil
		}
		return errResult("git failed: " + err.Error())
	}
	text, cut := capUTF8(out.Stdout, execOutputMax)
	return jsonResult(execOutput{ExitCode: out.ExitCode, Stdout: text, Stderr: out.Stderr, Truncated: cut || out.Truncated, Kira: out.Notes})
}
