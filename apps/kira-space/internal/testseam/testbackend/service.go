//go:build kiratest

package testbackend

import (
	"cmp"
	"context"
	"slices"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	wsandbox "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/agentsandbox"
	wlivework "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/livework"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/livework"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam/blocktest"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/agentsandbox"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// Test is the bound service of the test calls (testseam.Calls): each method a few lines over an
// exported function of the app. The calls that reach into the block are blocktest's.
type Test struct {
	b *Backend
	*blocktest.Test
}

// Service is what bind adds to the app's services; its name is testseam.Service.
func (b *Backend) Service() *Test { return &Test{b, b.blocks} }

// followed is a repository whose entry the test holds to set follow and focus.
type followed struct {
	entry   *gitsession.RepoEntry
	release func()
}

func refused(why string) error { return ipcerr.BadRequest("test call: " + why) }

// await is wait that ends with ctx; wait then goes on alone.
func await(ctx context.Context, wait func()) error {
	done := make(chan struct{})
	go func() {
		defer close(done)
		wait()
	}()
	select {
	case <-done:
		return nil
	case <-ctx.Done():
		return ctx.Err()
	}
}

func (t *Test) w() *appwire.Wired { return t.b.wired }

func (t *Test) ClockAdvance(_ context.Context, a testseam.ClockAdvanceArgs) error {
	if a.Ms < 0 {
		return refused("a clock only moves forward")
	}
	d := time.Duration(a.Ms) * time.Millisecond
	var clock *offsetClock
	switch a.Clock {
	case testseam.ClockScheduler:
		if t.b.scheduler == nil {
			return refused("clocks.schedulerStart is not set")
		}
		t.b.scheduler.Advance(d)
		return nil
	case testseam.ClockTasks:
		clock = t.b.tasks
	case testseam.ClockPhone:
		clock = t.b.phone
	case testseam.ClockAz:
		clock = t.b.azAt
	}
	if clock == nil {
		return refused("no such clock")
	}
	clock.advance(d)
	return nil
}

func (t *Test) ClockWait(ctx context.Context, a testseam.ClockWaitArgs) error {
	if a.Clock != testseam.ClockScheduler || t.b.scheduler == nil {
		return refused("only the scheduler clock set by clocks.schedulerStart has timers")
	}
	return t.b.scheduler.Wait(ctx, a.Waiters)
}

// capture keeps the servers a grant's MCP config is written with: only they hold the token.
type capture struct {
	harness.Provider
	servers *[]harness.MCPServer
}

func (c capture) MCPConfig(servers []harness.MCPServer) ([]byte, error) {
	*c.servers = servers
	return c.Provider.MCPConfig(servers)
}

func (t *Test) grant(url, authorization string, release func()) testseam.Grant {
	return testseam.Grant{
		ID: t.b.hold(release), URL: url,
		Token: strings.TrimPrefix(authorization, "Bearer "),
	}
}

func (t *Test) AgentGrant(_ context.Context, a testseam.AgentGrantArgs) (testseam.Grant, error) {
	agent := t.w().Agents.Active()
	if a.Provider != "" {
		p, ok := t.w().Agents.Registry.Get(a.Provider)
		if !ok {
			return testseam.Grant{}, refused("unknown provider")
		}
		agent = p
	}
	var servers []harness.MCPServer
	_, release, err := t.w().AdeBoard.RegisterSpaceGrant(agentmcp.Grant{
		RunID: a.RunID, TaskID: a.TaskID, SessionID: a.SessionID, Space: a.Space, Role: a.Role, Spawn: a.Spawn,
		SpawnAgents: a.SpawnAgents, ConfirmCreate: a.ConfirmCreate, StepID: a.StepID, RunnerPort: a.RunnerPort,
		Agent: capture{Provider: agent, servers: &servers},
	})
	if err != nil {
		return testseam.Grant{}, ipcerr.Wrap(err)
	}
	i := slices.IndexFunc(servers, func(s harness.MCPServer) bool { return s.Name == agentmcp.ServerName })
	if i < 0 {
		release()
		return testseam.Grant{}, ipcerr.T(ipcerr.CodeInternal, "backend.space.testing.noAppServer.body", nil)
	}
	return t.grant(servers[i].URL, servers[i].Headers["Authorization"], release), nil
}

func (t *Test) DbMcpGrant(ctx context.Context, a testseam.DbMcpGrantArgs) (testseam.Grant, error) {
	sessions := t.w().SessionGrants()
	entry, err := sessions.Grant(ctx, door.SessionGrant{
		SessionID: a.SessionID, TaskID: a.TaskID, StepID: a.StepID, RunID: a.RunID, Cwd: a.Cwd,
		Scope: string(a.Scope), RunnerPort: a.RunnerPort,
	})
	if err != nil {
		return testseam.Grant{}, ipcerr.Wrap(err)
	}
	release := func() { _, _ = sessions.Release(context.Background(), door.GrantRef{GrantID: entry.GrantID}) }
	return t.grant(entry.URL, string(entry.Headers["Authorization"]), release), nil
}

func (t *Test) Release(_ context.Context, a testseam.HoldArgs) error {
	t.b.release(a.ID)
	return nil
}

func (t *Test) SyncTaskFiles(ctx context.Context, a testseam.SyncTaskFilesArgs) (testseam.SyncTaskFilesResult, error) {
	reply, err := t.w().AdeBoard.SyncTaskFiles(ctx, agentmcp.SpaceCall{
		TaskID: a.TaskID, RunID: a.RunID, StepID: a.StepID, SessionID: a.SessionID, Role: a.Role,
	}, a.Paths)
	return testseam.SyncTaskFilesResult{Reply: reply}, ipcerr.Wrap(err)
}

func (t *Test) StopCheck(_ context.Context, a testseam.SessionArgs) (testseam.TextResult, error) {
	return testseam.TextResult{Text: t.w().AdeBoard.OnStop(a.SessionID)}, nil
}

func (t *Test) StopAnswer(_ context.Context, a testseam.SessionArgs) (testseam.TextResult, error) {
	return testseam.TextResult{Text: t.w().AdeBoard.StopAnswer(a.SessionID)}, nil
}

func agentEvent(a testseam.AgentEventArgs) harness.AgentEvent {
	return harness.AgentEvent{
		TerminalID: a.TerminalID, Event: harness.EventKind(a.Event), SessionID: a.SessionID, Cwd: a.Cwd, ToolName: a.ToolName,
		ToolUseID: a.ToolUseID, NotificationType: a.NotificationType, Message: a.Message, Source: a.Source,
		Reason: a.Reason, LastAssistantMessage: a.LastAssistantMessage, PromptSeen: a.PromptSeen,
		MailRefs: a.MailRefs, AgentID: a.AgentID, Background: a.Background, Wakes: a.Wakes,
		NeedsInput: a.NeedsInput, ReadPath: a.ReadPath,
	}
}

func (t *Test) AgentEvent(_ context.Context, a testseam.AgentEventArgs) error {
	t.w().Tracker.HandleEvent(agentEvent(a))
	return nil
}

func (t *Test) AgentAnswer(_ context.Context, a testseam.AgentEventArgs) (testseam.TextResult, error) {
	return testseam.TextResult{Text: t.w().Tracker.Answer(agentEvent(a))}, nil
}

func (t *Test) AgentHooks(_ context.Context, a testseam.AgentHooksArgs) (testseam.AgentHooksResult, error) {
	var out testseam.AgentHooksResult
	provider := cmp.Or(a.Provider, t.w().Agents.Active().ID())
	if a.TerminalID != "" {
		command, env, err := t.w().AgentHooks.Compose(provider, a.TerminalID, a.Cwd, a.Command, a.ConfigFile, a.AddDirs)
		if err != nil {
			return out, ipcerr.Wrap(err)
		}
		out.Command, out.Env = command, env
	}
	status := t.w().AgentHooks.Status(provider)
	out.Running, out.SettingsPath = status.Running, status.SettingsPath
	return out, nil
}

func (t *Test) FlushAgentHooks(context.Context) error {
	t.w().AgentHooks.Flush()
	return nil
}

func (t *Test) TrackerState(_ context.Context, a testseam.TrackerStateArgs) (testseam.TrackerStateResult, error) {
	tr := t.w().Tracker
	record, found := tr.RecordOf(a.TerminalID)
	reattached := tr.Reattached()
	slices.Sort(reattached)
	return testseam.TrackerStateResult{
		RecordID: record, Found: found, PendingTaskID: tr.PendingTaskOf(a.TerminalID),
		DraftHeld: tr.DraftHeld(cmp.Or(a.SessionID, record)), Reattached: reattached,
	}, nil
}

func (t *Test) TrackerCompose(_ context.Context, a testseam.TrackerComposeArgs) (testseam.TrackerComposeResult, error) {
	command, env, err := t.w().Tracker.Compose(a.TerminalID, a.Cwd, a.Command)
	return testseam.TrackerComposeResult{Command: command, Env: env}, ipcerr.Wrap(err)
}

func (t *Test) TrackerAbort(_ context.Context, a testseam.TerminalArgs) error {
	t.w().Tracker.Abort(a.TerminalID)
	return nil
}

func (t *Test) BoardState(_ context.Context, a testseam.BoardStateArgs) (testseam.BoardStateResult, error) {
	board := t.w().AdeBoard
	return testseam.BoardStateResult{Idle: board.Idle(), FilesSession: board.TaskFilesPeek(a.BranchID) != nil}, nil
}

func (t *Test) WaitBoard(ctx context.Context) error {
	return await(ctx, t.w().AdeBoard.WaitRefreshTails)
}

func (t *Test) Terminal(_ context.Context, a testseam.TerminalArgs) (testseam.TerminalResult, error) {
	window, found := t.w().TermRegistry.WindowOf(a.TerminalID)
	return testseam.TerminalResult{WindowKey: window, Found: found, Held: t.w().TermRegistry.HeldOutput(a.TerminalID)}, nil
}

func (t *Test) RunnerHeld(_ context.Context, a testseam.RunnerHeldArgs) (testseam.RunnerHeldResult, error) {
	fleet := t.w().AgentFleet
	if fleet == nil {
		return testseam.RunnerHeldResult{}, refused("runner is not set")
	}
	out := testseam.RunnerHeldResult{Items: convert[[]wlivework.Item](fleet.Held())}
	if a.Item != nil {
		out.Keeps = fleet.Keeps(convert[livework.Item](*a.Item))
	}
	return out, nil
}

func (t *Test) RunnerStopping(context.Context) error {
	if t.w().AgentFleet == nil {
		return refused("runner is not set")
	}
	t.w().AgentFleet.SetStopping()
	return nil
}

func (t *Test) StartOperation(_ context.Context, a testseam.StartOperationArgs) (testseam.StartOperationResult, error) {
	// The op outlives this call, so its origin goes on a context of its own.
	op := t.w().Ops.Log.Start(oplog.WithOrigin(context.Background(), oplog.Origin{
		Module: a.Module, Trigger: a.Trigger, TaskID: a.TaskID,
	}), oplog.Meta{Category: a.Category, Kind: a.Kind, Subject: a.Subject})
	// The cancel func only signals: Finish takes the log lock its caller holds.
	op.SetCancel(func() bool { go op.Finish(oplog.StatusCancelled, ""); return true })
	return testseam.StartOperationResult{OpID: op.ID()}, nil
}

// HoldRepoWrite takes the write lane of the repository at Dir until Release.
func (t *Test) HoldRepoWrite(ctx context.Context, a testseam.HoldRepoWriteArgs) (testseam.HoldArgs, error) {
	entry, done, err := t.w().Git.Registry().Acquire(ctx, "git", a.Dir)
	if err != nil {
		return testseam.HoldArgs{}, ipcerr.Wrap(err)
	}
	writeCtx, abort := context.WithCancel(context.Background())
	held, release, ended := make(chan struct{}), make(chan struct{}), make(chan error, 1)
	go func() {
		ended <- entry.Repo.Write(writeCtx, func(context.Context) error {
			close(held)
			<-release
			return nil
		})
	}()
	end := func() {
		close(release)
		<-ended
		abort()
		done()
	}
	select {
	case <-held:
		return testseam.HoldArgs{ID: t.b.hold(end)}, nil
	case err := <-ended:
		abort()
		done()
		return testseam.HoldArgs{}, ipcerr.Wrap(err)
	case <-ctx.Done():
		// A write that got the lane meanwhile leaves at once on the closed channel.
		abort()
		end()
		return testseam.HoldArgs{}, ctx.Err()
	}
}

// follow is the entry of the repository at dir, acquired once and kept until the app quits.
func (b *Backend) follow(ctx context.Context, dir string) (*gitsession.RepoEntry, error) {
	b.mu.Lock()
	kept := b.repos[dir]
	b.mu.Unlock()
	if kept != nil {
		return kept.entry, nil
	}
	// A slow acquire must not hold mu: Release and the teardown take it.
	entry, release, err := b.wired.Git.Registry().Acquire(ctx, "git", dir)
	if err != nil {
		return nil, err
	}
	b.mu.Lock()
	kept, down := b.repos[dir], b.down
	if kept == nil && !down {
		b.repos[dir] = &followed{entry: entry, release: release}
	}
	b.mu.Unlock()
	switch {
	case kept != nil:
		release()
		return kept.entry, nil
	case down:
		release()
		return nil, refused("the app is quitting")
	}
	return entry, nil
}

func (t *Test) FollowChecks(ctx context.Context, a testseam.FollowChecksArgs) (testseam.FollowChecksResult, error) {
	var out testseam.FollowChecksResult
	entry, err := t.b.follow(ctx, a.Dir)
	if err != nil {
		return out, ipcerr.Wrap(err)
	}
	if a.Follow != nil {
		entry.FollowChecks(*a.Follow)
	}
	if a.Focus != nil {
		entry.SyncChangeRequests(ctx, a.Focus, true)
	}
	for _, n := range a.Numbers {
		if entry.ChecksAwaited(n) {
			out.Awaited = append(out.Awaited, n)
		}
	}
	return out, nil
}

func (t *Test) CloseGitWindow(_ context.Context, a testseam.CloseGitWindowArgs) error {
	t.w().GitWindows.Reset(a.Key)
	return nil
}

func (t *Test) Sandbox(context.Context) (testseam.SandboxResult, error) {
	if t.b.sandbox == nil {
		return testseam.SandboxResult{}, refused("sandbox.mode is not fake")
	}
	return testseam.SandboxResult{Policies: convert[[]wsandbox.Policy](t.b.sandbox.Policies()), WatchedRun: t.b.sandbox.WatchedRun()}, nil
}

func (t *Test) InjectDenial(_ context.Context, a testseam.InjectDenialArgs) (testseam.InjectDenialResult, error) {
	if t.b.sandbox == nil {
		return testseam.InjectDenialResult{}, refused("sandbox.mode is not fake")
	}
	return testseam.InjectDenialResult{Watched: t.b.sandbox.Inject(a.RunID, agentsandbox.Denial{Op: a.Op, Target: a.Target})}, nil
}

func (t *Test) FakeAgent(context.Context) (testseam.FakeAgentResult, error) {
	if t.b.agent == nil {
		return testseam.FakeAgentResult{}, refused("agents.providers has no fake")
	}
	return testseam.FakeAgentResult{Headless: t.b.agent.Headless(), MCPConfigs: t.b.agent.MCPConfigs()}, nil
}

func (t *Test) HostLink(_ context.Context, a testseam.HostLinkArgs) error {
	if t.b.standIn == nil {
		return refused("runner.standIn is not set")
	}
	t.b.standIn.CutLink(a.Cut)
	return nil
}

func (t *Test) HostStart(_ context.Context, a testseam.HostStartArgs) error {
	if t.b.standIn == nil {
		return refused("runner.standIn is not set")
	}
	t.b.standIn.FailStart(a.Fail)
	return nil
}

func (t *Test) HostState(context.Context) (testseam.HostStateResult, error) {
	if t.b.standIn == nil {
		return testseam.HostStateResult{}, refused("runner.standIn is not set")
	}
	return testseam.HostStateResult{Running: t.b.standIn.Running()}, nil
}

// HostStop stops a host without stopping its work first.
func (t *Test) HostStop(ctx context.Context, a testseam.HostStopArgs) error {
	if t.w().HostsMgr == nil {
		return refused("runner is not set")
	}
	_, err := t.w().HostsMgr.Stop(ctx, a.HostID)
	return ipcerr.Wrap(err)
}
