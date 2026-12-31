package ade

import (
	"context"
	"encoding/json"
	"fmt"
	"log/slog"
	"path/filepath"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/agentsandbox"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
)

// tuiSandboxPlan is a launch's sandbox: the owner's choice resolved against the launch's folders.
type tuiSandboxPlan struct {
	owner agentsandbox.Owner
	in    agentsandbox.Input
	// taskWorktrees is the task's worktree folder, named in the agent's sandbox note.
	taskWorktrees string
}

type launchFiles struct {
	read        []string
	isolation   string
	contextFile string
	// ports are the runner proxy ports of an agent that runs on a runner.
	ports []int
}

type liveTUISandbox struct {
	sr      *sandboxRun
	taskID  string
	stop    func()
	started bool
	done    bool
}

// taskOwner is the task's sandbox choice, the one place that reads its columns.
func taskOwner(t model.AdeTask) agentsandbox.Owner {
	return agentsandbox.Owner{
		Access: agentsandbox.Access(t.SandboxAccess), Harden: t.SandboxHarden,
		Network: agentsandbox.NetworkMode(t.SandboxNetwork), Hosts: t.SandboxHosts,
	}.Normalized()
}

func wireSandbox(o agentsandbox.Owner) adewire.LaunchSandbox {
	return adewire.LaunchSandbox{Access: string(o.Access), Harden: o.Harden, Network: string(o.Network), Hosts: o.Hosts}.Normalized()
}

func ownerFromWire(sd adewire.LaunchSandbox) agentsandbox.Owner {
	return agentsandbox.Owner{
		Access: agentsandbox.Access(sd.Access), Harden: sd.Harden,
		Network: agentsandbox.NetworkMode(sd.Network), Hosts: sd.Hosts,
	}.Normalized()
}

// taskSandbox is the plan of the task sandbox for a launch in cwd; nil when none.
// Every agent of the task, spawned, resumed and restarted ones included, reads it.
func (b *TaskBoard) taskSandbox(tc *taskCtx, cwd string) (*tuiSandboxPlan, error) {
	owner := taskOwner(tc.task)
	if owner.Access == agentsandbox.AccessOff {
		return nil, nil
	}
	if tc.task.HostID != "" {
		return nil, notOnHost("The agent sandbox")
	}
	pl := agentsandbox.Places{Worktrees: []string{cwd}, TaskWorktrees: TaskWorktreeRoot(b.deps.HomeDir, tc.task.ID)}
	if err := fileservice.HostPrivate().MkdirAll(pl.TaskWorktrees); err != nil {
		return nil, fmt.Errorf("create task worktree folder: %w", err)
	}
	for _, br := range tc.branches {
		rec, err := b.deps.CodeRepos.Get(br.CodeRepoID)
		if err == nil && rec != nil && !slices.Contains(pl.GitRoots, rec.Root) {
			pl.GitRoots = append(pl.GitRoots, rec.Root)
		}
	}
	var err error
	if pl.TaskFolder, err = b.filesDir(tc.task.ID); err != nil {
		return nil, err
	}
	if pl.TaskFolder != "" {
		pl.DenyWrite = taskFolderDenyFiles(pl.TaskFolder)
	}
	if pl.CloneRoot, err = b.ensureCloneRoot(tc.task.ID); err != nil {
		return nil, err
	}
	in, _ := agentsandbox.OwnerPolicy(owner, pl)
	return &tuiSandboxPlan{owner: owner, in: in, taskWorktrees: pl.TaskWorktrees}, nil
}

// prepareTUISandbox prepares a manual session's sandbox; nil without an enforcer or a plan.
func (b *TaskBoard) prepareTUISandbox(ctx context.Context, recordID string, agent harness.Provider, plan *tuiSandboxPlan, files launchFiles) (*sandboxRun, error) {
	if b.deps.Sandbox == nil || plan == nil {
		return nil, nil
	}
	in := plan.in
	in.RunID = recordID
	in.Scratch = filepath.Join(b.deps.AgentDir, "sandbox", recordID+"-"+ids.New(ids.Sandbox))
	in.Cache = filepath.Join(b.deps.AgentDir, "sandbox-cache")
	in.Ports = append([]int{b.agent.Port()}, files.ports...)
	in.ReadFiles = files.read
	if files.isolation != "" {
		in.Allow = append(slices.Clone(in.Allow), files.isolation)
	}
	if files.contextFile != "" {
		in.ContextDir = filepath.Dir(files.contextFile)
	}
	rt := agentsandbox.DiscoverRuntime(ctx, agent, b.deps.AgentBin)
	pol, notes, err := agentsandbox.ResolvePolicy(in, rt)
	if err != nil {
		return nil, err
	}
	prep, err := b.deps.Sandbox.Prepare(pol, rt)
	if err != nil {
		_ = fileservice.Host().RemoveAll(pol.Scratch)
		return nil, err
	}
	sr := &sandboxRun{access: pol.Access, prep: prep, policy: pol, notes: notes, agent: agent, scratch: pol.Scratch}
	if len(pol.Write) > 0 {
		sr.taskWorktrees = plan.taskWorktrees
	}
	sr.release = func() { b.deps.Sandbox.Release(recordID) }
	return sr, nil
}

// applyTUISandbox puts the prepared sandbox on the launch: wrapper, permission flags, env, and the
// note on a new session's first message.
func (b *TaskBoard) applyTUISandbox(pa *PrepareArgs, sr *sandboxRun) {
	pa.Sandbox = sr.prep.Exec
	if sr.prep.Exec == nil {
		pa.Env = append(pa.Env, sr.prep.Env...)
	}
	for _, d := range sr.prep.AddDirs {
		if !slices.Contains(pa.AddDirs, d) {
			pa.AddDirs = append(pa.AddDirs, d)
		}
	}
	pa.DisallowedTools = append(slices.Clone(pa.DisallowedTools), sr.prep.Disallowed...)
	if pa.Resume == "" && pa.Resumes == "" && pa.Message != "" {
		// The task worktree folder is writable too, so git worktree add and remove work there.
		writable := sr.policy.Write
		if sr.taskWorktrees != "" {
			writable = append(slices.Clone(writable), sr.taskWorktrees)
		}
		note := llmprompts.AdeManualSandboxNote.Text(b.prompts(), llmprompts.SandboxNoteVars{
			Access: string(sr.access), Worktree: strings.Join(writable, ", "), Network: sr.policy.NetworkOn(),
			Hosts: sr.policy.Hosts, Enforced: b.deps.Sandbox.Support().Enforced,
		})
		pa.Message = strings.TrimRight(pa.Message, "\n") + "\n\n" + note
	}
}

func (b *TaskBoard) holdTUISandbox(recordID, taskID string, sr *sandboxRun) func() {
	live := &liveTUISandbox{sr: sr, taskID: taskID}
	b.runMu.Lock()
	prev := b.tuiSandbox[recordID]
	b.tuiSandbox[recordID] = live
	b.runMu.Unlock()
	if prev != nil {
		b.endTUISandbox(recordID, prev)
	}
	return func() { b.endTUISandbox(recordID, live) }
}

func (b *TaskBoard) endTUISandbox(recordID string, live *liveTUISandbox) {
	b.runMu.Lock()
	if live.done {
		b.runMu.Unlock()
		return
	}
	live.done = true
	current := b.tuiSandbox[recordID] == live
	if current {
		delete(b.tuiSandbox, recordID)
	}
	stop := live.stop
	live.stop = nil
	b.runMu.Unlock()
	if stop != nil {
		stop()
	}
	if current {
		live.sr.cleanup()
		return
	}
	_ = fileservice.Host().RemoveAll(live.sr.scratch)
}

// OnTUIAgentStarted is Tracker's agent-started target: the sandbox row is stored and the denial
// watch follows the shell's process tree.
func (b *TaskBoard) OnTUIAgentStarted(recordID string, pid int) {
	b.runMu.Lock()
	live := b.tuiSandbox[recordID]
	if live == nil || live.started {
		b.runMu.Unlock()
		return
	}
	live.started = true
	b.runMu.Unlock()
	sup := b.deps.Sandbox.Support()
	if err := b.storeSessionSandbox(recordID, live.sr, sup.Enforced, sup.Reason); err != nil {
		slog.Warn("ade: store session sandbox", "scope", "ade", "session", recordID, "err", err)
		return
	}
	b.notifySessions()
	stop := b.watchDenials(recordID, live.sr, pid,
		func(n int, listJSON string) { b.countSessionDenials(recordID, n, listJSON) },
		func(d agentsandbox.Denial) { b.recordDenial(live.taskID, recordID, live.sr, d) },
		b.notifySessions)
	b.runMu.Lock()
	if b.tuiSandbox[recordID] == live {
		live.stop = stop
		stop = nil
	}
	b.runMu.Unlock()
	if stop != nil { // the session ended while the watch started
		stop()
	}
}

func (b *TaskBoard) storeSessionSandbox(sessionID string, sr *sandboxRun, enforced bool, reason string) error {
	if b.deps.SessionSandbox == nil {
		return nil
	}
	raw, err := json.Marshal(sr.policy)
	if err != nil {
		return err
	}
	return b.deps.SessionSandbox.Upsert(repos.AdeSessionSandbox{
		SessionID: sessionID, Access: string(sr.access), Enforced: enforced, Reason: reason,
		PolicyJSON: string(raw), Profile: sr.prep.Profile,
	})
}

func (b *TaskBoard) countSessionDenials(sessionID string, delta int, listJSON string) {
	if b.deps.SessionSandbox == nil || delta == 0 {
		return
	}
	if err := b.deps.SessionSandbox.AddDenials(sessionID, delta, listJSON); err != nil {
		slog.Warn("ade: count session sandbox denial", "scope", "ade", "session", sessionID, "err", err)
	}
}

func (b *TaskBoard) badgeSessions(out []adewire.Session) {
	if b.deps.SessionSandbox == nil {
		return
	}
	var ids []string
	for _, s := range out {
		if s.Mode == model.AdeSessionModeTUI {
			ids = append(ids, s.ID)
		}
	}
	rows, err := b.deps.SessionSandbox.Badges(ids)
	if err != nil {
		slog.Warn("ade: session sandbox badges", "scope", "ade", "err", err)
		return
	}
	for i := range out {
		if row, ok := rows[out[i].ID]; ok {
			out[i].Sandbox = badgeFrom(row.Access, row.Enforced, row.DenialCount, row.DenialsJSON)
		}
	}
}

// sandboxTUI confines a manual session launch when its plan asks; a resume that now runs unconfined
// drops its old row.
func (b *TaskBoard) sandboxTUI(ctx context.Context, pa *PrepareArgs, recordID string, agent harness.Provider, plan *tuiSandboxPlan, app *harness.AppConfig, mcpConfig string) (*sandboxRun, error) {
	files := launchFiles{read: []string{mcpConfig}, isolation: pa.IsolationDir}
	if pa.BriefFile != "" {
		files.read = append(files.read, pa.BriefFile)
	}
	if ap, dp := b.runnerPorts(ctx, agent.ID()); ap != 0 {
		files.ports = []int{ap, dp}
	}
	if app != nil {
		for _, f := range app.Files {
			files.read = append(files.read, f)
		}
	}
	if plan != nil && b.deps.ContextFile != nil {
		var err error
		if files.contextFile, err = b.deps.ContextFile(); err != nil {
			return nil, err
		}
		pa.ContextFile = files.contextFile
	}
	sr, err := b.prepareTUISandbox(ctx, recordID, agent, plan, files)
	if err != nil {
		return nil, err
	}
	if sr == nil {
		if pa.Resume != "" && b.deps.SessionSandbox != nil {
			if err := b.deps.SessionSandbox.Delete(recordID); err != nil {
				return nil, err
			}
		}
		return nil, nil
	}
	b.applyTUISandbox(pa, sr)
	return sr, nil
}
