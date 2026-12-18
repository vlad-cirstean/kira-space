package ade

import (
	"context"
	"errors"
	"fmt"
	"path/filepath"
	"regexp"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/harness"
)

// agent.spawn: the orchestrator starts a named agent session. Kira launches it, so host, Docker and
// sandbox stay Kira's; the session is a step-role agent of the task with no spawn power of its own.

// LaunchOpener opens a launch's terminal in a window and waits for the window's ack.
type LaunchOpener func(ctx context.Context, launch adewire.Launch, taskID, branchID string) error

// SetLaunchOpener sets the seam that opens a backend-started launch in a window.
func (b *TaskBoard) SetLaunchOpener(open LaunchOpener) {
	b.openerMu.Lock()
	b.opener = open
	b.openerMu.Unlock()
}

func (b *TaskBoard) launchOpener() LaunchOpener {
	b.openerMu.Lock()
	defer b.openerMu.Unlock()
	return b.opener
}

var agentNameRe = regexp.MustCompile(`^[a-z][a-z0-9-]{0,31}$`)

// reservedAgentNames are recipients a spawned agent cannot take.
var reservedAgentNames = []string{mailOrchestrator, mailUser, "kira"}

// LaunchAgent implements agentmcp.SpaceTools.
func (b *TaskBoard) LaunchAgent(ctx context.Context, call agentmcp.SpaceCall, args agentmcp.LaunchAgentArgs) (agentmcp.LaunchAgentResult, error) {
	tr, err := b.tracker()
	if err != nil {
		return agentmcp.LaunchAgentResult{}, agentmcp.ToolError("Interactive sessions are not available.")
	}
	open := b.launchOpener()
	if open == nil {
		return agentmcp.LaunchAgentResult{}, agentmcp.ToolError("E_NO_WINDOW: Kira Space has no window to open the agent in. Ask the user to open Kira Space on their computer, then call agent.spawn again.")
	}
	if err := checkLaunchArgs(args); err != nil {
		return agentmcp.LaunchAgentResult{}, err
	}
	agent, err := b.agentProvider(call, args.Provider)
	if err != nil {
		return agentmcp.LaunchAgentResult{}, err
	}
	mdl, effort := args.Model, args.Effort
	checked, err := harness.CheckLaunch(ctx, agent, b.deps.AgentBin, mdl, effort)
	if err != nil {
		return agentmcp.LaunchAgentResult{}, agentmcp.ToolError(err.Error())
	}
	note := ""
	if !checked {
		note = "The model was not checked: " + agent.Label() + " could not list its models."
	}

	// The window opens the terminal, which takes the task lock: prepare under it, open without.
	var prep preparedLaunch
	err = b.reconcileOnMiss(ctx, call, missHint{repo: args.Repo, dir: args.Worktree}, func() error {
		var err error
		prep, err = b.prepareLaunch(ctx, tr, call, args, agent, mdl, effort)
		return err
	})
	if err != nil {
		return agentmcp.LaunchAgentResult{}, err
	}
	tc, sb, cwd, launch := prep.tc, prep.sb, prep.cwd, prep.launch
	if err := open(ctx, launch, tc.task.ID, sb.ID); err != nil {
		tr.Abort(launch.TerminalID)
		return agentmcp.LaunchAgentResult{}, agentmcp.ToolError("The window did not open the agent: " + err.Error())
	}
	spawned := adewire.Spawned{Name: args.Name, Provider: agent.ID(), Model: mdl, Effort: effort, Worktree: cwd}
	if err := b.appendEvent(tc.task.ID, adewire.EventSpawn, b.actorOf(call), eventData{Spawn: &spawned}); err != nil {
		return agentmcp.LaunchAgentResult{}, err
	}
	return agentmcp.LaunchAgentResult{Name: args.Name, Provider: agent.ID(), Model: mdl, Effort: effort, Worktree: cwd, Note: note}, nil
}

// checkLaunchArgs rejects the spawn arguments that need no task state.
func checkLaunchArgs(args agentmcp.LaunchAgentArgs) error {
	if !agentNameRe.MatchString(args.Name) || slices.Contains(reservedAgentNames, args.Name) {
		msg := "name is lowercase letters, digits and dashes, starts with a letter, at most 32 characters, and is not orchestrator, user or kira."
		if s := []rune(slug(args.Name)); len(s) > 0 {
			if t := strings.TrimRight(string(s[:min(len(s), 32)]), "-"); t != args.Name && agentNameRe.MatchString(t) && !slices.Contains(reservedAgentNames, t) {
				msg += fmt.Sprintf(" Try %q.", t)
			}
		}
		return agentmcp.ToolError(msg)
	}
	if (args.Repo == "") == (args.Worktree == "") {
		return agentmcp.ToolError("Give exactly one of repo and worktree.")
	}
	return nil
}

// agentProvider is the provider named, else the caller's own, else the Agent setting.
func (b *TaskBoard) agentProvider(call agentmcp.SpaceCall, id string) (harness.Provider, error) {
	if id == "" && call.SessionID != "" {
		if rec, err := b.deps.Sessions.Get(call.SessionID); err == nil && rec != nil {
			id = rec.Provider
		}
	}
	agent, err := b.agentFor(id)
	if err != nil {
		return nil, agentmcp.ToolError(fmt.Sprintf("unknown provider %q; valid: %s.", id, strings.Join(b.deps.Agent.Registry.IDs(), ", ")))
	}
	return agent, nil
}

// agentTarget resolves the task branch row and the worktree the agent starts in.
func (b *TaskBoard) agentTarget(ctx context.Context, tc *taskCtx, args agentmcp.LaunchAgentArgs) (model.AdeTaskBranch, string, error) {
	none := rowMiss{"No worktree of this task matches. Create one first with state worktree.add, then call agent.spawn again."}
	if args.Worktree != "" {
		want := filepath.Clean(args.Worktree)
		for _, sb := range tc.branches {
			if sb.Name == "" {
				continue
			}
			path, err := b.worktreeOf(ctx, sb)
			if err != nil {
				return sb, "", err
			}
			if path != "" && filepath.Clean(path) == want {
				return sb, path, nil
			}
		}
		return model.AdeTaskBranch{}, "", none
	}
	sb, err := b.pickMineRow(tc, args.Repo, "", none.Error(), "Repo %s has several worktrees on this task; give worktree (a path from state.yaml) instead of repo.")
	if err != nil {
		return sb, "", err
	}
	path, _, err := b.launchGate(ctx, tc, sb)
	if err != nil {
		return sb, "", toolErrOf(err)
	}
	return sb, path, nil
}

func toolErrOf(err error) error {
	if errors.Is(err, ErrSetupPending) {
		return agentmcp.ToolError(err.Error())
	}
	return toolErr(err)
}

// preparedLaunch is a spawn ready for the window to open.
type preparedLaunch struct {
	tc     *taskCtx
	sb     model.AdeTaskBranch
	cwd    string
	launch adewire.Launch
}

// prepareLaunch resolves the spawn's target and prepares its launch, under the task lock.
func (b *TaskBoard) prepareLaunch(ctx context.Context, tr *Tracker, call agentmcp.SpaceCall, args agentmcp.LaunchAgentArgs, agent harness.Provider, mdl, effort string) (preparedLaunch, error) {
	mu := b.taskMu(call.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.spaceCtx(call.TaskID)
	if err != nil {
		return preparedLaunch{}, err
	}
	sessions, err := b.deps.Sessions.ListRunning(call.TaskID)
	if err != nil {
		return preparedLaunch{}, err
	}
	for _, rec := range sessions {
		if sessionName(rec) == args.Name {
			return preparedLaunch{}, agentmcp.ToolError(fmt.Sprintf("an agent named %q is already running; pick another name.", args.Name))
		}
	}
	// The record lands at Compose, after the lock drops: a launch still starting holds its name.
	if tr.hasPending(func(p pendingIntent) bool { return p.TaskID == call.TaskID && p.Name == args.Name }) {
		return preparedLaunch{}, agentmcp.ToolError(fmt.Sprintf("an agent named %q is already starting; pick another name.", args.Name))
	}
	sb, cwd, err := b.agentTarget(ctx, tc, args)
	if err != nil {
		return preparedLaunch{}, err
	}
	pa := PrepareArgs{
		TaskID: tc.task.ID, BranchID: sb.ID, Cwd: cwd, Message: args.Prompt, Provider: agent.ID(),
		Name: args.Name, Model: mdl, Effort: effort,
	}
	launch, err := b.prepareWithGrant(ctx, tr, tc, pa, opSpawn)
	if err != nil {
		return preparedLaunch{}, toolErrOf(err)
	}
	return preparedLaunch{tc, sb, cwd, launch}, nil
}
