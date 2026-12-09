package ade

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitprepare"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
	"github.com/kirathecat/kira-studio/internal/harness"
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
	// TaskStore is the Store of the task folder in hostID, starting the host when it is down unless
	// StartsHost(ctx) is false: then a host that is not started answers hosts.ErrNotStarted.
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

type noHostStartKey struct{}

// withoutHostStart marks ctx so opening a host task's folder never starts a stopped host: a
// background writer must not undo a stop the user made.
func withoutHostStart(ctx context.Context) context.Context {
	return context.WithValue(ctx, noHostStartKey{}, true)
}

// StartsHost reports whether opening a host task's folder under ctx may start its host.
func StartsHost(ctx context.Context) bool {
	return ctx.Value(noHostStartKey{}) == nil
}

// hostStore is the Store of a host task's folder. Opening it may start the host (unless ctx came
// through withoutHostStart), so it is bounded.
func (b *TaskBoard) hostStore(ctx context.Context, hostID, taskID string) (store.Follower, error) {
	if b.deps.Hosts == nil {
		return nil, invalid("Docker hosts are not available")
	}
	ctx, cancel := context.WithTimeout(ctx, hostStoreWait)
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

// checkWorkflowHost refuses a workflow with a review step on a host task: the review panes that
// send and finish a round are not available there, so the step would wait forever.
func checkWorkflowHost(hostID string, wf adewire.Workflow) error {
	if hostID == "" {
		return nil
	}
	for _, st := range wf.Steps {
		if st.Kind == adewire.KindReview {
			return notOnHost("Review steps")
		}
	}
	return nil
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
	mu := b.repoMutex(sb.CodeRepoID)
	mu.Lock()
	base, name, fresh, err := b.hostSeedPlan(ctx, sb, naming)
	mu.Unlock()
	if err != nil {
		return worktreeResult{}, err
	}
	if err := b.deps.Logs.Reset(repos.AdeLogSetup, sb.ID, sb.TaskID); err != nil {
		return worktreeResult{}, err
	}
	b.seededLogs.Store(sb.ID, true)
	sink := b.newLogSink(repos.AdeLogSetup, sb.ID, sb.TaskID)
	// One seed per host and repo at a time: they share the host's bare repo.
	smu := b.repoMutex("host-seed|" + hostID + "|" + sb.CodeRepoID)
	smu.Lock()
	path, err := b.deps.Hosts.Seed(ctx, hostID, sb.CodeRepoID, base, name, func(line string) { sink.add(logEvent, line) })
	smu.Unlock()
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

// hostSeedPlan decides what a host seed starts from and names the branch; the repo lock is held.
func (b *TaskBoard) hostSeedPlan(ctx context.Context, sb model.AdeTaskBranch, naming newBranchName) (base, name string, fresh bool, err error) {
	entry, err := b.openRepo(ctx, sb.CodeRepoID)
	if err != nil {
		return "", "", false, err
	}
	inv, err := entry.BranchInventory(ctx)
	if err != nil {
		return "", "", false, err
	}
	sc, err := b.baseCtxFor(ctx, entry, sb.CodeRepoID)
	if err != nil {
		return "", "", false, err
	}
	fresh = sb.Name == ""
	name = sb.Name
	if fresh {
		br := sc.resolveBase(sb)
		if !br.ok {
			return "", "", false, invalid("the base of this task's branch is not available")
		}
		if name, err = b.claimBranchName(sb, naming, inv); err != nil {
			return "", "", false, err
		}
		return br.name, name, true, nil
	}
	if _, local := localBranch(inv, name); !local {
		// Remote-only: the mirror takes its base from a local head, so create the tracking
		// branch first or the host branch would start from main and lose the remote commits.
		rb, ok := remoteBranch(inv, name)
		if !ok {
			return "", "", false, invalid("branch %s was not found", name)
		}
		res, err := entry.RunOp(ctx, b.conn.ID, boardConnLabel, gitsession.OpRequest{Kind: "branchCreate", Name: name, StartPoint: rb.Remote + "/" + rb.Short})
		if err != nil {
			return "", "", false, err
		}
		if !res.OK {
			msg := "git refused"
			if res.Error != nil {
				msg = res.Error.Message
			}
			return "", "", false, invalid("tracking branch %s: %s", name, msg)
		}
	}
	return name, name, false, nil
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
// local runner otherwise. Zero ports keep a Local agent on this process's own listeners; a host
// task's launch that cannot use its host's runner is refused, never run on this machine.
func (b *TaskBoard) runnerPortsOf(ctx context.Context, taskID, provider string) (agent, db int, err error) {
	host, err := b.hostOfTask(taskID)
	if err != nil {
		return 0, 0, err
	}
	if host == "" {
		agent, db = b.runnerPorts(ctx, provider)
		return agent, db, nil
	}
	_, agent, db, err = b.hostPorts(ctx, host, provider)
	return agent, db, err
}

// hostPorts is the runner of host and the proxy ports a launch of provider uses there.
func (b *TaskBoard) hostPorts(ctx context.Context, host, provider string) (rh RunnerHost, agent, db int, err error) {
	if b.deps.Hosts == nil || b.deps.GrantStore == nil {
		return nil, 0, 0, invalid("Docker hosts are not available")
	}
	if p, perr := b.deps.Agent.For(provider); perr == nil {
		if _, ok := p.(harness.HookDecoder); !ok {
			return nil, 0, 0, notOnHost("This agent")
		}
	}
	rh, err = b.hostRunner(ctx, host)
	if err != nil {
		return nil, 0, 0, err
	}
	a, d, ok := rh.MCPPorts(ctx, provider)
	if !ok {
		return nil, 0, 0, b.hostDown(host, errors.New("mcp proxy unavailable"))
	}
	return rh, a, d, nil
}

// hostRunner is the runner of a host task's host; a runner that does not answer is a named refusal.
func (b *TaskBoard) hostRunner(ctx context.Context, host string) (RunnerHost, error) {
	rh, err := b.deps.Hosts.Runner(ctx, host)
	if err != nil {
		return nil, b.hostDown(host, err)
	}
	return rh, nil
}

// hostDown is the refusal of work for a host whose runner does not answer.
func (b *TaskBoard) hostDown(host string, cause error) error {
	slog.Warn("ade: host runner", "scope", "ade", "host", host, "err", cause)
	name := host
	if n, err := b.deps.Hosts.Name(host); err == nil {
		name = n
	}
	return invalid("%s", i18n.T("backend.space.hosts.runnerDown.body", map[string]string{"host": name}))
}
