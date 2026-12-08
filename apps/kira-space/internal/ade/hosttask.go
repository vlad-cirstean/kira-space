package ade

import (
	"context"
	"fmt"
	"log/slog"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitprepare"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"github.com/kirathecat/kira-studio/internal/procgroup"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// HostPlace is where the tasks of a Docker host run: seeding, the host worktree path and the
// host's runner. Nil: every task is Local.
type HostPlace interface {
	// Name is the display name of hostID, or an error when no such host exists.
	Name(hostID string) (string, error)
	// Seed puts base of the repository into the host and creates the task worktree there; each
	// step prints a line through log. It returns the worktree's host path.
	Seed(ctx context.Context, hostID, repoID, base, branch string, log func(line string)) (string, error)
	// Worktree is the host path of the worktree of branch of repoID.
	Worktree(repoID, branch string) string
	// Runner is the runner of hostID, starting the host when it is down.
	Runner(ctx context.Context, hostID string) (RunnerHost, error)
	// TaskStore is the Store of the task folder in hostID, starting the host when it is down.
	TaskStore(ctx context.Context, hostID, taskID string) (store.Follower, error)
	// TaskRoot is the host path of the task folder.
	TaskRoot(taskID string) string
	// Work is the work volume in a host: worktrees, task folders and launch files live under it.
	Work() string
}

// hostOfTask is the Docker host of a task: "" for Local.
func (b *TaskBoard) hostOfTask(taskID string) (string, error) {
	if b.deps.Tasks == nil {
		return "", nil
	}
	t, err := b.deps.Tasks.GetTask(taskID)
	if err != nil {
		return "", err
	}
	return t.HostID, nil
}

// hostOpsNote is the prompt text that names what runs in a host task's host and what routes
// through the desktop; "" for a Local task.
func (b *TaskBoard) hostOpsNote(taskID string) (string, error) {
	host, err := b.hostOfTask(taskID)
	if err != nil || host == "" {
		return "", err
	}
	if b.deps.Hosts == nil {
		return "", invalid("Docker hosts are not available")
	}
	name, err := b.deps.Hosts.Name(host)
	if err != nil {
		return "", err
	}
	return llmprompts.HostOps.Text(b.prompts(), llmprompts.HostOpsVars{Host: name, Work: b.deps.Hosts.Work()}), nil
}

// hostStore is the Store of a host task's folder. Opening it may start the host, so it is bounded.
func (b *TaskBoard) hostStore(hostID, taskID string) (store.Follower, error) {
	if b.deps.Hosts == nil {
		return nil, invalid("Docker hosts are not available")
	}
	ctx, cancel := context.WithTimeout(b.ctx, hostStoreWait)
	defer cancel()
	st, err := b.deps.Hosts.TaskStore(ctx, hostID, taskID)
	if err != nil {
		return nil, fmt.Errorf("host task folder: %w", err)
	}
	return st, nil
}

// hostStoreWait bounds how long opening a host task's folder waits for its host to start.
const hostStoreWait = 2 * time.Minute

// refuseOnHost is the named refusal of a feature a host task does not have. A Local task passes.
func (b *TaskBoard) refuseOnHost(taskID, feature string) error {
	host, err := b.hostOfTask(taskID)
	if err != nil || host == "" {
		return err
	}
	return notOnHost(feature)
}

func notOnHost(feature string) error {
	return invalid("%s", i18n.T("backend.space.hosts.notOnHost.body", map[string]string{"feature": feature}))
}

// checkNewTaskHost validates the host of a task being created: it exists, and the kind runs there.
func (b *TaskBoard) checkNewTaskHost(hostID, kind string) error {
	if hostID == "" {
		return nil
	}
	if b.deps.Hosts == nil {
		return invalid("Docker hosts are not available")
	}
	if _, err := b.deps.Hosts.Name(hostID); err != nil {
		return invalid("host %q not found", hostID)
	}
	switch kind {
	case model.AdeTaskKindOrchestrator:
		return notOnHost("Orchestrator tasks")
	case model.AdeTaskKindReview:
		return notOnHost("Review tasks")
	}
	return nil
}

// hostWorktree seeds the task's repo into its host and returns the worktree there. The branch is
// named as a Local one would be; the base is the branch the task starts from.
func (b *TaskBoard) hostWorktree(ctx context.Context, hostID string, rec model.CodeRepo, sb model.AdeTaskBranch, naming newBranchName) (worktreeResult, error) {
	if b.deps.Hosts == nil {
		return worktreeResult{}, invalid("Docker hosts are not available")
	}
	entry, err := b.openRepo(ctx, sb.CodeRepoID)
	if err != nil {
		return worktreeResult{}, err
	}
	inv, err := entry.BranchInventory(ctx)
	if err != nil {
		return worktreeResult{}, err
	}
	sc, err := b.baseCtxFor(ctx, entry, sb.CodeRepoID)
	if err != nil {
		return worktreeResult{}, err
	}
	base, fresh := sc.mainName, sb.Name == ""
	name := sb.Name
	if fresh {
		br := sc.resolveBase(sb)
		if !br.ok {
			return worktreeResult{}, invalid("the base of this task's branch is not available")
		}
		base = br.name
		if name, err = b.claimBranchName(sb, naming, inv); err != nil {
			return worktreeResult{}, err
		}
	} else if _, local := localBranch(inv, name); local {
		base = name
	}
	if err := b.deps.Logs.Reset(repos.AdeLogSetup, sb.ID, sb.TaskID); err != nil {
		return worktreeResult{}, err
	}
	b.seededLogs.Store(sb.ID, true)
	sink := b.newLogSink(repos.AdeLogSetup, sb.ID, sb.TaskID)
	path, err := b.deps.Hosts.Seed(ctx, hostID, sb.CodeRepoID, base, name, func(line string) { sink.add(logEvent, line) })
	sink.flush()
	if err != nil {
		b.seededLogs.Delete(sb.ID)
		if fresh {
			if rerr := b.deps.Tasks.SetBranchName(sb.ID, ""); rerr != nil {
				slog.Warn("ade: release branch name", "scope", "ade", "branch", sb.ID, "err", rerr)
			}
		}
		return worktreeResult{}, fmt.Errorf("host seed: %w", err)
	}
	return worktreeResult{Path: path, Name: name, Fresh: true}, nil
}

// hostWorktreeOf is the host path of a host task's branch row; "" before the branch has a name.
func (b *TaskBoard) hostWorktreeOf(sb model.AdeTaskBranch) string {
	if sb.Name == "" {
		return ""
	}
	return b.deps.Hosts.Worktree(sb.CodeRepoID, sb.Name)
}

// setupHostRunner is the Runner of a host task's prepare script: a pipe session of the host's
// runner. A Local task returns nil.
func (b *TaskBoard) setupHostRunner(ctx context.Context, sb model.AdeTaskBranch) (gitprepare.Runner, error) {
	host, err := b.hostOfTask(sb.TaskID)
	if err != nil || host == "" {
		return nil, err
	}
	rh, err := b.deps.Hosts.Runner(ctx, host)
	if err != nil {
		return nil, fmt.Errorf("host runner: %w", err)
	}
	return gitprepare.NewLaunchRunner(func(ctx context.Context, argv []string, o procgroup.Opts) (procgroup.Exit, error) {
		return rh.NewRun("setup-"+sb.ID, func(context.Context) bool { return false }).Run(ctx, argv, o)
	}), nil
}

// runnerPortsOf are the proxy ports a task's launch uses: its host's runner for a host task, the
// local runner otherwise. Zero ports keep the agent on this process's own listeners.
func (b *TaskBoard) runnerPortsOf(ctx context.Context, taskID, provider string) (agent, db int) {
	host, err := b.hostOfTask(taskID)
	if err != nil || host == "" {
		return b.runnerPorts(ctx, provider)
	}
	if b.deps.Hosts == nil || b.deps.GrantStore == nil {
		return 0, 0
	}
	rh, err := b.deps.Hosts.Runner(ctx, host)
	if err != nil {
		slog.Warn("ade: host runner", "scope", "ade", "host", host, "err", err)
		return 0, 0
	}
	if a, d, ok := rh.MCPPorts(ctx, provider); ok {
		return a, d
	}
	return 0, 0
}
