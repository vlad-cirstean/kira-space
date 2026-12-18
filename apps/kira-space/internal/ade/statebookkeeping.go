package ade

import (
	"context"
	"fmt"
	"path/filepath"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
)

// state worktree.add, branch.switch and branch.rename: Kira builds the git argv, the agent names
// branches. They run the exec pipeline (site, gates, repo lock), then write the task's rows
// directly.

// AddWorktree implements agentmcp.SpaceTools: a worktree on a new branch (base given) or an
// existing one, at the path given, else a fresh folder in the task's worktree folder.
func (b *TaskBoard) AddWorktree(ctx context.Context, call agentmcp.SpaceCall, args agentmcp.AddWorktreeArgs) (agentmcp.GitStateResult, error) {
	tc, err := b.stateGitTask(ctx, call)
	if err != nil {
		return agentmcp.GitStateResult{}, err
	}
	rec, declared, err := b.stateRepo(ctx, tc, args.Repo)
	if err != nil {
		return agentmcp.GitStateResult{}, err
	}
	branch, base := strings.TrimSpace(args.Branch), strings.TrimSpace(args.Base)
	path, err := b.stateWorktreePath(ctx, call, tc, rec, args.Path)
	if err != nil {
		return agentmcp.GitStateResult{}, err
	}
	cmd := execcmd.GitCmd{Verb: "worktree", Sub: "add", Op: execcmd.GitWorktreeAdd, Branch: branch, From: base, Path: path, New: base != ""}
	cmd.Argv = []string{"worktree", "add", path, branch}
	if base != "" {
		cmd.Argv = []string{"worktree", "add", path, "-b", branch, base}
	}
	p, out, err := b.runStateGit(ctx, call, cmd, rec.Root)
	if err != nil {
		if base == "" && strings.Contains(err.Error(), "invalid reference") {
			err = agentmcp.ToolError(err.Error() + " Pass base to create the branch.")
		}
		return agentmcp.GitStateResult{}, err
	}
	return agentmcp.GitStateResult{Repo: p.nick, Branch: branch, Worktree: path, Notes: append(declared, out.Notes...)}, nil
}

// stateWorktreePath is where worktree.add puts the worktree: the folder the agent named, else a
// fresh folder in the task's worktree folder.
func (b *TaskBoard) stateWorktreePath(_ context.Context, call agentmcp.SpaceCall, tc *taskCtx, rec model.CodeRepo, given string) (string, error) {
	if given = strings.TrimSpace(given); given != "" {
		if !filepath.IsAbs(given) {
			given = filepath.Join(b.callerCwd(call), given)
		}
		return filepath.Clean(given), nil
	}
	root, err := b.ensureTaskWorktreeRoot(tc.task.ID)
	if err != nil {
		return "", agentmcp.ToolError("Cannot create the task's worktree folder: " + err.Error())
	}
	return b.freshWorktreePath(filepath.Join(root, pathSegment(rec.Name))), nil
}

// SwitchBranch implements agentmcp.SpaceTools: a worktree of the task moves to another branch.
func (b *TaskBoard) SwitchBranch(ctx context.Context, call agentmcp.SpaceCall, args agentmcp.SwitchBranchArgs) (agentmcp.GitStateResult, error) {
	if _, err := b.stateGitTask(ctx, call); err != nil {
		return agentmcp.GitStateResult{}, err
	}
	dir := strings.TrimSpace(args.Worktree)
	if dir == "" {
		dir = b.callerCwd(call)
	}
	if dir == "" {
		return agentmcp.GitStateResult{}, agentmcp.ToolError("Name the worktree: branch.switch runs in one of your task worktrees (state.yaml repos[].worktree).")
	}
	branch, base := strings.TrimSpace(args.Branch), strings.TrimSpace(args.Base)
	cmd := execcmd.GitCmd{Verb: "switch", Op: execcmd.GitSwitch, Branch: branch, From: base, New: base != "", Argv: []string{"switch", branch}}
	if base != "" {
		cmd.Argv = []string{"switch", "-c", branch, base}
	}
	p, out, err := b.runStateGit(ctx, call, cmd, dir)
	if err != nil {
		return agentmcp.GitStateResult{}, err
	}
	return agentmcp.GitStateResult{Repo: p.nick, Branch: branch, Worktree: p.dir, Notes: out.Notes}, nil
}

// RenameBranch implements agentmcp.SpaceTools: the task's own branch gets another name.
func (b *TaskBoard) RenameBranch(ctx context.Context, call agentmcp.SpaceCall, args agentmcp.RenameBranchArgs) (agentmcp.GitStateResult, error) {
	tc, err := b.stateGitTask(ctx, call)
	if err != nil {
		return agentmcp.GitStateResult{}, err
	}
	row, err := b.pickMineRow(tc, args.Repo, args.Branch, "No created branch of yours matches on this task.", "")
	if err != nil {
		return agentmcp.GitStateResult{}, err
	}
	at, err := b.newAttachCache().worktree(ctx, row)
	if err != nil {
		return agentmcp.GitStateResult{}, err
	}
	dir := cmpNonEmpty(at.own, at.attached)
	if dir == "" {
		return agentmcp.GitStateResult{}, agentmcp.ToolError(fmt.Sprintf("Branch %s has no worktree of yours; add one with state worktree.add first.", row.Name))
	}
	name := strings.TrimSpace(args.Name)
	cmd := execcmd.GitCmd{Verb: "branch", Op: execcmd.GitBranchRename, Branch: name, From: row.Name, Argv: []string{"branch", "-m", row.Name, name}}
	p, out, err := b.runStateGit(ctx, call, cmd, dir)
	if err != nil {
		return agentmcp.GitStateResult{}, err
	}
	return agentmcp.GitStateResult{Repo: p.nick, Branch: name, Worktree: dir, Notes: out.Notes}, nil
}

// stateGitTask loads the task and refuses one that runs in a Docker host: its git is plain Bash
// there.
func (b *TaskBoard) stateGitTask(ctx context.Context, call agentmcp.SpaceCall) (*taskCtx, error) {
	tc, err := b.spaceCtx(call.TaskID)
	if err != nil {
		return nil, err
	}
	if host, err := b.hostOfTask(call.TaskID); err != nil {
		return nil, err
	} else if host != "" {
		return nil, agentmcp.ToolError("This task runs in a Docker host: use git in Bash there for worktrees and branches.")
	}
	if err := b.spaceWritable(ctx, tc); err != nil {
		return nil, err
	}
	return tc, nil
}

// stateRepo is the repo a bookkeeping call names; the only repo of the task when it names none. A
// registered repo the task lacks is declared on first use; declared holds the note for that.
func (b *TaskBoard) stateRepo(ctx context.Context, tc *taskCtx, ref string) (rec model.CodeRepo, declared []string, err error) {
	reg, cfgs, err := b.registeredCandidates()
	if err != nil {
		return model.CodeRepo{}, nil, err
	}
	cands := b.taskCandidates(tc, cfgs)
	id := ""
	switch {
	case strings.TrimSpace(ref) != "":
		if id, err = resolveRepoRef(ref, cands, "task"); err != nil {
			rid, rerr := resolveRepoRef(ref, reg, "registered")
			if rerr != nil {
				return model.CodeRepo{}, nil, err
			}
			if _, err := b.DeclareRepos(ctx, tc.task.ID, []string{rid}); err != nil {
				return model.CodeRepo{}, nil, err
			}
			id = rid
			declared = []string{fmt.Sprintf("note: repo %s is now on this task", strings.TrimSpace(ref))}
		}
	case len(cands) == 1:
		id = cands[0].id
	case len(cands) == 0:
		return model.CodeRepo{}, nil, agentmcp.ToolError("This task has no repo. Name one, or declare it with state repo.declare.")
	default:
		names := make([]string, len(cands))
		for i, c := range cands {
			names[i] = cmpNonEmpty(c.nickname, c.name)
		}
		return model.CodeRepo{}, nil, agentmcp.ToolError("This task has several repos; name one: " + strings.Join(names, ", ") + ".")
	}
	r, err := b.deps.CodeRepos.Get(id)
	if err != nil || r == nil {
		return model.CodeRepo{}, nil, agentmcp.ToolError("The repo is no longer registered.")
	}
	return *r, declared, nil
}

// runStateGit validates a state command, then runs it in dir like an exec call; a refusal or a
// failed git is the agent's to read.
func (b *TaskBoard) runStateGit(ctx context.Context, call agentmcp.SpaceCall, cmd execcmd.GitCmd, dir string) (*gitPlanned, dbmcp.GitOutcome, error) {
	cmd.Effect = execcmd.Write
	for _, err := range []error{execcmd.CheckGitName("branch", cmd.Branch), checkStateFrom(cmd)} {
		if err != nil {
			return nil, dbmcp.GitOutcome{}, agentmcp.ToolError(err.Error())
		}
	}
	cmd.Dir = dir
	o := dbmcp.ApprovalOrigin{TaskID: call.TaskID, RunID: call.RunID, StepID: call.StepID, SessionID: call.SessionID}
	ctx = gitOrigin(ctx, o)
	var last *gitPlanned
	out, err := b.runGit(ctx, func() (*gitPlanned, error) {
		p, err := b.planGitCmd(ctx, o, cmd)
		last = p
		return p, err
	})
	switch {
	case err != nil && ctx.Err() != nil:
		return nil, out, err
	case err != nil:
		return nil, out, agentmcp.ToolError(capFirst(strings.TrimSuffix(err.Error(), ".")) + ".")
	case out.ExitCode != 0:
		return nil, out, agentmcp.ToolError(fmt.Sprintf("git failed (exit %d): %s", out.ExitCode, strings.TrimSpace(out.Stderr)))
	}
	return last, out, nil
}

// checkStateFrom validates a state command's start point or rename source.
func checkStateFrom(cmd execcmd.GitCmd) error {
	switch {
	case cmd.From == "":
		return nil
	case cmd.Op == execcmd.GitBranchRename:
		return execcmd.CheckGitName("branch", cmd.From)
	}
	return execcmd.CheckGitRev(cmd.From)
}
