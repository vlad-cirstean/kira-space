package ade

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"slices"
	"strings"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/agentsandbox"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// Confines headless agents: resolves each run's policy, applies the sandbox to the process spec,
// records denials, serves sandbox git tools.

type sandboxRun struct {
	access  agentsandbox.Access
	prep    agentsandbox.Prepared
	policy  agentsandbox.Policy
	tracker agentsandbox.Tracker
	agent   agentsandbox.Namer
	grant   *agentmcp.SandboxGrant
	scratch string
	notes   []string
	release func()
}

type sandboxTarget struct {
	codeRepoID, branch, worktree string
}

func (sr *sandboxRun) cleanup() {
	if sr == nil {
		return
	}
	if sr.release != nil {
		sr.release()
	}
	if sr.scratch != "" {
		_ = fileservice.Host().RemoveAll(sr.scratch)
	}
}

const denialFlushEvery = time.Second

func (b *TaskBoard) watchDenials(id string, sr *sandboxRun, pid int, count func(n int, listJSON string), onNew func(agentsandbox.Denial), changed func()) func() {
	var (
		mu      sync.Mutex
		pending int
		flushed time.Time
		timer   *time.Timer
	)
	flush := func(listJSON string) {
		mu.Lock()
		n := pending
		pending, flushed = 0, time.Now()
		if timer != nil {
			timer.Stop()
			timer = nil
		}
		mu.Unlock()
		count(n, listJSON)
	}
	stop := b.deps.Sandbox.Watch(pid, id, func(d agentsandbox.Denial) {
		if !sr.tracker.Add(d) {
			mu.Lock()
			pending++
			wait := denialFlushEvery - time.Since(flushed)
			if wait > 0 && timer == nil {
				timer = time.AfterFunc(wait, func() { flush("") })
			}
			mu.Unlock()
			if wait <= 0 {
				flush("")
			}
			return
		}
		mu.Lock()
		pending++
		mu.Unlock()
		onNew(d)
		list, _ := sr.tracker.Snapshot()
		raw, err := json.Marshal(list)
		if err != nil {
			slog.Warn("ade: encode sandbox denials", "scope", "ade", "sandbox", id, "err", err)
			return
		}
		flush(string(raw))
		changed()
	})
	return func() {
		stop()
		flush("")
	}
}

func (b *TaskBoard) sandboxTargetOf(runID string) (sandboxTarget, error) {
	v, ok := b.sandboxTargets.Load(runID)
	if !ok {
		return sandboxTarget{}, errors.New("this run has no sandbox git access")
	}
	return v.(sandboxTarget), nil
}

// FetchRemote implements agentmcp.SandboxGit: it fetches one remote of the run's repo.
func (b *TaskBoard) FetchRemote(ctx context.Context, runID, remote string) (agentmcp.RemoteResult, error) {
	t, err := b.sandboxTargetOf(runID)
	if err != nil {
		return agentmcp.RemoteResult{}, err
	}
	entry, err := b.fetchTarget(ctx, t, remote)
	if err != nil {
		return agentmcp.RemoteResult{}, err
	}
	// The network step runs outside repoMutex but queues behind other ADE remote ops on the repo.
	res, err := b.runRemote(ctx, t.codeRepoID, entry, gitsession.RemoteOpParams{Kind: "fetch", Remote: remote})
	if err != nil {
		return agentmcp.RemoteResult{}, err
	}
	return remoteResult(remote, t.branch, res)
}

func (b *TaskBoard) fetchTarget(ctx context.Context, t sandboxTarget, remote string) (*gitsession.RepoEntry, error) {
	mu := b.repoMutex(t.codeRepoID)
	mu.Lock()
	defer mu.Unlock()
	entry, err := b.openRepo(ctx, t.codeRepoID)
	if err != nil {
		return nil, err
	}
	names, err := entry.Remotes(ctx)
	if err != nil {
		return nil, err
	}
	if !slices.Contains(names, remote) {
		return nil, agentmcp.ToolError("remote must be one of: " + strings.Join(names, ", "))
	}
	return entry, nil
}

func (b *TaskBoard) PushBranch(ctx context.Context, runID string, force bool) (agentmcp.RemoteResult, error) {
	t, err := b.sandboxTargetOf(runID)
	if err != nil {
		return agentmcp.RemoteResult{}, err
	}
	entry, remote, params, err := b.pushTarget(ctx, t, force)
	if err != nil {
		return agentmcp.RemoteResult{}, err
	}
	res, err := b.runRemote(ctx, t.codeRepoID, entry, params)
	if err != nil {
		return agentmcp.RemoteResult{}, err
	}
	out, err := remoteResult(remote, t.branch, res)
	b.notifyBoard()
	return out, err
}

// pushTarget checks the worktree and preflights the push under the repo lock; the push runs after
// it drops.
func (b *TaskBoard) pushTarget(ctx context.Context, t sandboxTarget, force bool) (*gitsession.RepoEntry, string, gitsession.RemoteOpParams, error) {
	mu := b.repoMutex(t.codeRepoID)
	mu.Lock()
	defer mu.Unlock()
	entry, err := b.openRepo(ctx, t.codeRepoID)
	if err != nil {
		return nil, "", gitsession.RemoteOpParams{}, err
	}
	head, err := entry.WorktreeHeadRef(ctx, t.worktree)
	if err != nil {
		return nil, "", gitsession.RemoteOpParams{}, err
	}
	if head != "refs/heads/"+t.branch {
		return nil, "", gitsession.RemoteOpParams{}, agentmcp.ToolError("your worktree is not on " + t.branch)
	}
	remote := forcePushRemote(ctx, entry, t.branch)
	if remote == "" {
		return nil, "", gitsession.RemoteOpParams{}, agentmcp.ToolError("the repo has no remote to push to")
	}
	pf, err := entry.PushPreflightTo(ctx, remote, t.branch, t.branch)
	if err != nil {
		return nil, "", gitsession.RemoteOpParams{}, err
	}
	if pf.ProtectedBy != nil {
		return nil, "", gitsession.RemoteOpParams{}, agentmcp.ToolError(t.branch + " is a protected branch")
	}
	params := gitsession.RemoteOpParams{Kind: "push", Remote: remote, Branch: t.branch, RemoteBranch: t.branch, SetUpstream: pf.Upstream == nil}
	if force {
		params = gitsession.RemoteOpParams{Kind: "forcePush", Remote: remote, Branch: t.branch, RemoteBranch: t.branch, ExpectedRemoteTip: pf.RemoteTip}
	}
	return entry, remote, params, nil
}

func remoteResult(remote, branch string, res gitsession.RemoteOpResult) (agentmcp.RemoteResult, error) {
	if res.Error != nil {
		return agentmcp.RemoteResult{}, agentmcp.ToolError(res.Error.Message)
	}
	var lines []string
	for _, u := range res.Updates {
		from, to := "none", "none"
		if u.From != nil {
			from = short(*u.From)
		}
		if u.To != nil {
			to = short(*u.To)
		}
		lines = append(lines, fmt.Sprintf("%s %s..%s", u.Ref, from, to))
	}
	if len(lines) == 0 {
		lines = append(lines, "up to date")
	}
	return agentmcp.RemoteResult{Remote: remote, Branch: branch, Output: strings.Join(lines, "\n")}, nil
}

func short(sha string) string {
	if len(sha) > 8 {
		return sha[:8]
	}
	return sha
}

// sandboxSupport is whether this OS enforces step sandboxes; Reason is the notice when not.
func (b *TaskBoard) sandboxSupport() adewire.SandboxSupport {
	if b.deps.Sandbox != nil {
		if sup := b.deps.Sandbox.Support(); sup.Enforced {
			return adewire.SandboxSupport{Enforced: true}
		} else {
			return adewire.SandboxSupport{Reason: agentsandbox.NotEnforcedText(b.deps.Agent.Active())}
		}
	}
	return adewire.SandboxSupport{Reason: agentsandbox.NotEnforcedText(b.deps.Agent.Active())}
}

func badgeFrom(access string, enforced bool, denialCount int, denialsJSON string) *adewire.RunSandboxBadge {
	badge := &adewire.RunSandboxBadge{Access: access, Enforced: enforced, Denials: denialCount}
	var list []agentsandbox.Denial
	if json.Unmarshal([]byte(denialsJSON), &list) == nil && len(list) > 0 {
		last := list[len(list)-1]
		badge.Last = last.Op + " " + last.Target
	}
	return badge
}

func sandboxDetail(access string, enforced bool, reason, profile, policyJSON, denialsJSON string, denialCount int) adewire.RunSandboxDetail {
	out := adewire.RunSandboxDetail{
		Access: access, Enforced: enforced, Reason: reason, Profile: profile, DenialCount: denialCount,
		Write: []string{}, Read: []string{}, Allow: []string{}, Denials: []adewire.SandboxDenial{},
	}
	var pol agentsandbox.Policy
	if err := json.Unmarshal([]byte(policyJSON), &pol); err == nil {
		out.Write, out.Read, out.Allow = nonNil(pol.Write), nonNil(pol.Read), nonNil(pol.Allow)
		out.Network = pol.Network
	}
	var list []agentsandbox.Denial
	if err := json.Unmarshal([]byte(denialsJSON), &list); err == nil {
		for _, d := range list {
			out.Denials = append(out.Denials, adewire.SandboxDenial{At: d.At.UnixMilli(), Op: d.Op, Target: d.Target, Process: d.Process})
		}
	}
	return out
}
