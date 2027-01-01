package ade

import (
	"context"
	"errors"
	"fmt"
	"os"
	"slices"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentcfg"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/ids"
)

// tuiBinding ties a TUI record to the agent MCP grant its launch registered.
type tuiBinding struct {
	release func()
}

// launchGate makes the branch's worktree exist and its setup finish before a session opens,
// returning the worktree path and the branch name: a draft row gets its branch named and created
// here. The task mutex is held.
func (b *TaskBoard) launchGate(ctx context.Context, tc *taskCtx, sb model.AdeTaskBranch) (path, name string, err error) {
	if err := b.checkNotArchiving(tc.task.ID); err != nil {
		return "", "", err
	}
	setups, err := b.deps.Tasks.SetupByBranch()
	if err != nil {
		return "", "", err
	}
	if s, ok := setups[sb.ID]; ok && s.State != model.AdeSetupReady {
		return "", "", setupGateError(sb, s)
	}
	return b.makeWorktree(ctx, tc, sb)
}

// errReviewUnprepared refuses a launch on a foreign branch with no worktree: its prepare script
// is someone else's code, so the owner approves it through worktree.prepare.
func errReviewUnprepared(sb model.AdeTaskBranch) error {
	return invalid("the worktree of %s (someone else’s) is not prepared: call state worktree.prepare", sb.Name)
}

// makeWorktree returns the row's worktree, creating it (and its branch for a draft row) and
// starting its setup when missing.
func (b *TaskBoard) makeWorktree(ctx context.Context, tc *taskCtx, sb model.AdeTaskBranch) (path, name string, err error) {
	path, err = b.worktreeOf(ctx, sb)
	if err != nil {
		return "", "", err
	}
	if path != "" {
		return path, sb.Name, nil
	}
	if sb.Kind == model.AdeBranchKindReview {
		return "", "", errReviewUnprepared(sb)
	}
	return b.createWorktree(ctx, tc, sb)
}

// createWorktree makes the row's worktree (and its branch for a draft row) and starts its setup.
func (b *TaskBoard) createWorktree(ctx context.Context, tc *taskCtx, sb model.AdeTaskBranch) (path, name string, err error) {
	rec, err := b.deps.CodeRepos.Get(sb.CodeRepoID)
	if err != nil {
		return "", "", err
	}
	if rec == nil {
		return "", "", invalid("code repo %s not found", sb.CodeRepoID)
	}
	res, err := b.ensureWorktree(ctx, *rec, sb, newBranchName{title: taskTitle(tc.task, tc.branches)})
	if err != nil {
		return "", "", err
	}
	sb.Name = res.Name
	if res.Fresh {
		if err := b.startSetup(*rec, sb, res.Name, res.Path); err != nil {
			return "", "", err
		}
		if s, err := b.deps.Tasks.GetSetup(sb.ID); err != nil {
			return "", "", err
		} else if s != nil && s.State != model.AdeSetupReady {
			return "", "", setupGateError(sb, *s)
		}
	}
	return res.Path, res.Name, nil
}

// provisionBefore creates the row's worktree before the caller takes the task lock, so rows of
// different repos create at once. free is the caller's own refusal checks under the lock: a
// refusal skips the create and the locked path reports it.
func (b *TaskBoard) provisionBefore(ctx context.Context, sb model.AdeTaskBranch, free func(tc *taskCtx, sb model.AdeTaskBranch) error) error {
	mu := b.taskMu(sb.TaskID)
	mu.Lock()
	tc, err := b.loadTaskCtx(sb.TaskID)
	if err == nil {
		cur, ok := tc.branch(sb.ID)
		if !ok {
			err = invalid("branch %s is not on a live task", sb.ID)
		} else {
			err = free(tc, cur)
		}
	}
	mu.Unlock()
	if err != nil {
		return nil
	}
	_, err = joinOp(ctx, b, "provision:"+sb.ID, func(ctx context.Context) (struct{}, error) {
		return struct{}{}, b.provision(ctx, sb.ID)
	})
	return err
}

// provision is launchGate's create step without the task lock; a setup still running or failed is
// left for the gate to report.
func (b *TaskBoard) provision(ctx context.Context, branchID string) error {
	sb, err := b.deps.Tasks.GetBranch(branchID)
	if err != nil {
		return err
	}
	done, err := b.beginProvision(sb.TaskID)
	if err != nil {
		return err
	}
	defer done()
	tc, err := b.loadTaskCtx(sb.TaskID)
	if err != nil {
		return err
	}
	if sb, _ = tc.branch(branchID); sb.ID == "" {
		return nil
	}
	if s, err := b.deps.Tasks.GetSetup(sb.ID); err != nil || (s != nil && s.State != model.AdeSetupReady) {
		return err
	}
	if _, _, err := b.makeWorktree(ctx, tc, sb); err != nil {
		if errors.Is(err, ErrSetupPending) {
			return nil
		}
		return err
	}
	return nil
}

// ErrSetupPending marks a launch refused while a worktree's prepare script runs; the bridge maps it
// to E_PREPARING so a dialog can wait.
var ErrSetupPending = errors.New("ade: worktree setup pending")

type setupPendingError struct{ msg string }

func (e setupPendingError) Error() string        { return e.msg }
func (e setupPendingError) Is(target error) bool { return target == ErrSetupPending }

func setupGateError(sb model.AdeTaskBranch, s model.AdeWorktreeSetup) error {
	if s.State == model.AdeSetupRunning {
		return setupPendingError{fmt.Sprintf("preparing the worktree of %s; try again when it is ready", sb.Name)}
	}
	reason := s.Note
	if reason == "" {
		reason = "see its log"
	}
	return invalid("the worktree setup of %s failed: %s", sb.Name, reason)
}

func (b *TaskBoard) repoNick(tc *taskCtx, sb model.AdeTaskBranch) string {
	return tc.nick[sb.CodeRepoID]
}

func (b *TaskBoard) runningTUI(match func(model.AdeSession) bool) (*model.AdeSession, error) {
	rows, err := b.deps.Sessions.ListRunningTUI()
	if err != nil {
		return nil, err
	}
	for i := range rows {
		if match(rows[i]) {
			return &rows[i], nil
		}
	}
	return nil, nil
}

func (b *TaskBoard) tracker() (*Tracker, error) {
	if b.deps.Tracker == nil {
		return nil, invalid("interactive sessions are not available")
	}
	return b.deps.Tracker, nil
}

func launchOf(res PrepareResult) adewire.Launch {
	return adewire.Launch{TerminalID: res.TerminalID, SessionID: res.RecordID, Command: res.Command, Cwd: res.Cwd}
}

// TakeOver resumes a stopped TUI record in Claude Code (`claude --resume`).
func (b *TaskBoard) TakeOver(ctx context.Context, args adewire.TakeOverArgs) (adewire.Launch, error) {
	tr, err := b.tracker()
	if err != nil {
		return adewire.Launch{}, err
	}
	rec, err := b.takeOverSession(tr, args)
	if err != nil {
		return adewire.Launch{}, err
	}

	mu := b.taskMu(rec.TaskID)
	mu.Lock()
	defer mu.Unlock()
	launch, err := b.takeOverLocked(ctx, tr, rec, opTakeOver, "")
	if err == nil && orchestratorSession(*rec) {
		b.resetRestarts(rec.TaskID)
	}
	return launch, err
}

// takeOverLocked opens the row's conversation in a TUI, task lock held; a message is submitted at
// the input once open.
func (b *TaskBoard) takeOverLocked(ctx context.Context, tr *Tracker, rec *model.AdeSession, kind, message string) (adewire.Launch, error) {
	// takeOverSession's check ran before the lock, so a concurrent call may have opened it since.
	if err := b.ensureNotOpen(tr, rec); err != nil {
		return adewire.Launch{}, err
	}
	tc, err := b.loadTaskCtx(rec.TaskID)
	if err != nil {
		return adewire.Launch{}, err
	}
	// The row is stopped here, so it never matches itself; a supervised restart leaves the crashed
	// record takeable beside its successor.
	if orchestratorSession(*rec) {
		if err := b.checkSingleOrchestrator(tr, tc, rec.TaskID); err != nil {
			return adewire.Launch{}, err
		}
	}
	cwd, moved, err := b.takeOverCwd(ctx, tc, rec)
	if err != nil {
		return adewire.Launch{}, err
	}
	if rec.AgentSessionID == "" {
		id, err := tr.learnSessionID(rec.ID)
		if err != nil {
			return adewire.Launch{}, err
		}
		if id == "" {
			return adewire.Launch{}, errSessionIDUnknown()
		}
		rec.AgentSessionID = id
	}

	pa := PrepareArgs{TaskID: rec.TaskID, BranchID: rec.BranchID, Name: rec.Name, Model: rec.Model, Effort: rec.Effort, Cwd: cwd, Message: message}
	// Resume pins the recorded cwd, so a TUI record whose directory moved resumes by conversation
	// id.
	if rec.Mode == model.AdeSessionModeTUI && !moved {
		pa.Resume = rec.ID
	} else {
		pa.Resumes = rec.AgentSessionID
	}
	pa.Provider = rec.Provider
	return b.prepareWithGrant(ctx, tr, tc, pa, kind)
}

var errSessionGone = invalid("the session is not running")

func (b *TaskBoard) closeTUILocked(tr *Tracker, rec *model.AdeSession) error {
	if b.deps.CloseTerminal == nil {
		return invalid("interactive sessions are not available")
	}
	terminalID, ok := tr.TerminalOf(rec.ID)
	if !ok {
		return errSessionGone
	}
	if err := tr.Stop(rec.ID); err != nil {
		if errors.Is(err, ErrSessionNotRunning) {
			return errSessionGone
		}
		return err
	}
	// Blocks until the process exits, so a resumed claude never shares the conversation file.
	if err := b.deps.CloseTerminal(terminalID); err != nil {
		return fmt.Errorf("ade: close terminal: %w", err)
	}
	return nil
}

// CloseSession ends a running session and keeps its history; Take over resumes it.
func (b *TaskBoard) CloseSession(_ context.Context, args adewire.CloseSessionArgs) error {
	rec, err := b.deps.Sessions.Get(args.SessionID)
	if err != nil {
		return err
	}
	if rec == nil || rec.TaskID == "" {
		return invalid("session %s is not a task session", args.SessionID)
	}
	if rec.State != model.AdeSessionStateRunning {
		return invalid("the session is not running")
	}
	if rec.Mode != model.AdeSessionModeTUI {
		return invalid("the session is not running")
	}
	tr, err := b.tracker()
	if err != nil {
		return err
	}
	mu := b.taskMu(rec.TaskID)
	mu.Lock()
	defer mu.Unlock()
	if rec, err = b.deps.Sessions.Get(args.SessionID); err != nil {
		return err
	}
	if rec == nil || rec.State != model.AdeSessionStateRunning {
		return invalid("the session is not running")
	}
	return b.closeTUILocked(tr, rec)
}

// RestartSession closes a running session and resumes its conversation as Take over does.
func (b *TaskBoard) RestartSession(ctx context.Context, args adewire.RestartSessionArgs) (adewire.Launch, error) {
	tr, err := b.tracker()
	if err != nil {
		return adewire.Launch{}, err
	}
	rec, err := b.deps.Sessions.Get(args.SessionID)
	if err != nil {
		return adewire.Launch{}, err
	}
	if rec == nil || rec.TaskID == "" {
		return adewire.Launch{}, invalid("session %s is not a task session", args.SessionID)
	}
	// Held across Stop, close and resume: a concurrent Take over would resume while the old process
	// still writes the conversation.
	mu := b.taskMu(rec.TaskID)
	mu.Lock()
	defer mu.Unlock()
	if rec, err = b.deps.Sessions.Get(args.SessionID); err != nil {
		return adewire.Launch{}, err
	}
	if rec == nil || rec.TaskID == "" {
		return adewire.Launch{}, invalid("session %s is not a task session", args.SessionID)
	}
	if rec.Mode != model.AdeSessionModeTUI {
		return adewire.Launch{}, invalid("the session is not running")
	}
	if rec.State != model.AdeSessionStateRunning {
		return adewire.Launch{}, invalid("the session is not running")
	}
	if err := b.closeTUILocked(tr, rec); err != nil {
		return adewire.Launch{}, err
	}
	if rec, err = b.deps.Sessions.Get(rec.ID); err != nil {
		return adewire.Launch{}, err
	}
	return b.takeOverLocked(ctx, tr, rec, opRestart, "")
}

// ensureNotOpen rejects a session whose conversation runs in a TUI or has one prepared and not yet
// composed.
func (b *TaskBoard) ensureNotOpen(tr *Tracker, rec *model.AdeSession) error {
	if rec.Mode == model.AdeSessionModeTUI && rec.State == model.AdeSessionStateRunning {
		return invalid("the session is already open")
	}
	if rec.AgentSessionID == "" {
		return nil // no id yet, so nothing else shares the conversation
	}
	open, err := b.runningTUI(func(s model.AdeSession) bool { return s.AgentSessionID == rec.AgentSessionID })
	if err != nil {
		return err
	}
	if open != nil {
		return invalid("the conversation is already open")
	}
	if tr.hasPending(func(p pendingIntent) bool { return p.AgentSessionID == rec.AgentSessionID }) {
		return invalid("a launch of the conversation is already starting")
	}
	return nil
}

// takeOverSession loads the row and rejects one that is not takeable.
func (b *TaskBoard) takeOverSession(tr *Tracker, args adewire.TakeOverArgs) (*model.AdeSession, error) {
	rec, err := b.deps.Sessions.Get(args.SessionID)
	if err != nil {
		return nil, err
	}
	if rec == nil || rec.TaskID == "" {
		return nil, invalid("session %s is not a task session", args.SessionID)
	}
	if err := b.ensureNotOpen(tr, rec); err != nil {
		return nil, err
	}
	return rec, nil
}

// takeOverCwd gates the session's branch and returns its cwd, falling back to the gate path when
// the directory moved.
func (b *TaskBoard) takeOverCwd(ctx context.Context, tc *taskCtx, rec *model.AdeSession) (cwd string, moved bool, err error) {
	gatePath := ""
	if rec.BranchID != "" {
		sb, ok := tc.branch(rec.BranchID)
		if !ok {
			return "", false, invalid("the session's branch is no longer on the task")
		}
		if gatePath, _, err = b.launchGate(ctx, tc, sb); err != nil {
			return "", false, err
		}
	}
	if rec.BranchID == "" {
		// A host task's folder lives in the host: the local disk never holds it.
		host, err := b.hostOfTask(rec.TaskID)
		if err != nil {
			return "", false, err
		}
		if host != "" {
			dir, err := b.hostTaskFolder(ctx, host, rec.TaskID)
			if err != nil {
				return "", false, err
			}
			// Resume by conversation id: Resume pins a recorded cwd the local disk lacks.
			return dir, true, nil
		}
	}
	if info, statErr := fileservice.Host().Stat(rec.Cwd); statErr != nil || !info.Dir {
		if gatePath == "" {
			return "", false, invalid("%s no longer exists", rec.Cwd)
		}
		return gatePath, true, nil
	}
	return rec.Cwd, false, nil
}

// prepareWithGrant registers the agent MCP grant every task TUI launch carries and prepares the
// launch under the task's sandbox.
func (b *TaskBoard) prepareWithGrant(ctx context.Context, tr *Tracker, tc *taskCtx, pa PrepareArgs, kind string) (_ adewire.Launch, err error) {
	agent, err := b.agentFor(pa.Provider)
	if err != nil {
		return adewire.Launch{}, err
	}
	pa.Provider = agent.ID()
	if err := b.withTaskFolderArgs(&pa, tc.task.ID); err != nil {
		return adewire.Launch{}, err
	}
	pa.Op = b.startSessionOp(ctx, kind, tc.task.ID, agent.Label(), "")
	defer func() {
		if err != nil {
			pa.Op.Finish(oplog.StatusError, err.Error())
		}
	}()
	if pa.Resume == "" && pa.RecordID == "" {
		pa.RecordID = ids.NewID()
	}
	grant := agentmcp.Grant{TaskID: tc.task.ID, SessionID: cmpNonEmpty(pa.Resume, pa.RecordID), Space: true, Role: roleOf(pa.Name), Spawn: pa.Name == "" && tc.task.ParentID == "", SpawnAgents: pa.Name != "" && b.rules().StepAgentsSpawn, Agent: agent}
	grant.ConfirmCreate = grant.Spawn && b.rules().ConfirmTaskCreate
	var dbPort int
	grant.RunnerPort, dbPort, err = b.runnerPortsOf(ctx, tc.task.ID, agent.ID())
	if err != nil {
		return adewire.Launch{}, err
	}
	var tools []harness.MCPTool
	releaseDb, err := b.grantDbMcp(ctx, door.SessionGrant{SessionID: grant.SessionID, TaskID: tc.task.ID, Cwd: pa.Cwd, RunnerPort: dbPort}, &grant)
	if err != nil {
		return adewire.Launch{}, err
	}
	cfg, release, err := b.RegisterSpaceGrant(grant)
	if err != nil {
		releaseDb()
		return adewire.Launch{}, err
	}
	release = joinRelease(release, releaseDb)
	tools = append(tools, agentmcp.SpaceToolIDs...)
	if grant.Spawn {
		tools = append(tools, agentmcp.OrchestratorToolIDs...)
	}
	pa.MCPConfig, pa.AllowedTools = cfg, withDbMcpTool(harness.ToolNames(agent, tools...))
	if dir, derr := b.filesDir(tc.task.ID); derr == nil && dir != "" {
		pa.AllowedTools = appendMissing(pa.AllowedTools, taskFolderAllows(dir)...)
		denied := taskFolderDenies(append([]string{dir}, b.childFolders(tc.task.ID)...))
		pa.DisallowedTools = append(slices.Clone(pa.DisallowedTools), denied...)
	}
	stem := ids.New(ids.TUI)
	prep, err := b.prepareApp(ctx, agentcfg.Launch{Provider: agent, Kind: harness.LaunchInteractive, Dir: b.deps.AgentDir, Stem: stem})
	if err != nil {
		release()
		return adewire.Launch{}, err
	}
	pa.App = prep.App
	pa.Hermetic = b.hermetic()
	releaseIso := func() {}
	if pa.Hermetic {
		if pa.IsolationDir, releaseIso, err = harness.PrepareIsolation(agent, b.deps.AgentDir, stem, os.Environ()); err != nil {
			release()
			prep.Release()
			return adewire.Launch{}, fmt.Errorf("hermetic launch: %w", err)
		}
	}
	recordID := cmpNonEmpty(pa.Resume, pa.RecordID)
	releaseSandbox := func() {}
	releaseBrief := func() {}
	plan, err := b.taskSandbox(tc, pa.Cwd)
	if err != nil {
		release()
		prep.Release()
		releaseIso()
		return adewire.Launch{}, err
	}
	rec := model.AdeSession{ID: recordID, Mode: model.AdeSessionModeTUI, TaskID: tc.task.ID, BranchID: pa.BranchID, Name: pa.Name, Cwd: pa.Cwd}
	if pa.BriefFile, releaseBrief, err = b.writeBriefFile(agent, rec, stem); err != nil {
		release()
		prep.Release()
		releaseIso()
		return adewire.Launch{}, err
	}
	if sr, err := b.sandboxTUI(ctx, &pa, recordID, agent, plan, prep.App, cfg); err != nil {
		releaseBrief()
		release()
		prep.Release()
		releaseIso()
		return adewire.Launch{}, err
	} else if sr != nil {
		releaseSandbox = b.holdTUISandbox(recordID, tc.task.ID, sr)
	}
	b.requeueSent(tc.task.ID, launchMailNames(pa, recordID)...)
	if pa.Resume == "" && pa.Name == "" {
		pa.Message, pa.MailIDs, pa.MailRef = b.withWaitingMail(agent, pa.TaskID, pa.Message)
	}
	res, err := tr.Prepare(pa)
	if err != nil {
		releaseBrief()
		release()
		prep.Release()
		releaseIso()
		releaseSandbox()
		return adewire.Launch{}, err
	}
	pa.Op.SetCommand(res.Command)
	b.bindTUI(res.RecordID, func() { release(); prep.Release(); releaseIso(); releaseSandbox(); releaseBrief() })
	return launchOf(res), nil
}

func (b *TaskBoard) bindTUI(record string, release func()) {
	b.runMu.Lock()
	prev := b.tuiGrants[record]
	b.tuiGrants[record] = tuiBinding{release: release}
	b.runMu.Unlock()
	if prev.release != nil {
		prev.release()
	}
}

// OnTUIStopped is Tracker.OnStopped's target: it releases the record's agent MCP grant.
func (b *TaskBoard) OnTUIStopped(recordID string) {
	b.scheduleSessionRepos(recordID, "stop")
	b.endShells(recordID, true)
	b.runMu.Lock()
	bind, ok := b.tuiGrants[recordID]
	delete(b.tuiGrants, recordID)
	b.runMu.Unlock()
	if ok {
		bind.release()
	}
	// Off this call: its caller may hold the task mutex.
	b.goTracked(b.readdressNotices)
}

func (b *TaskBoard) StartBranch(ctx context.Context, args adewire.StartBranchArgs) (adewire.Launch, error) {
	return b.startBranch(ctx, args.BranchID, opStart, func(*taskCtx) string { return "" }, func(tc *taskCtx, sb model.AdeTaskBranch, path string) (string, bool) {
		if args.Message != "" {
			return b.fixPredicted(args.Message, []model.AdeTaskBranch{sb}, map[string]string{sb.ID: path}), false
		}
		return composeStartMessage(b.prompts(), taskTitle(tc.task, tc.branches), tc.task.JiraKey, tc.task.JiraURL,
			repoLine{Nick: b.repoNick(tc, sb), Branch: sb.Name, Worktree: path},
			b.filesVarsFor(tc), b.worktreeOffer(tc.task.ID), kindNoteOf(tc.task)), true
	})
}

// noFirstMessage leaves the agent at its input.
func noFirstMessage(*taskCtx, model.AdeTaskBranch, string) (string, bool) { return "", false }

// firstMessage supplies a branch start's first prompt once the worktree is ready; briefed reports
// that it already holds what the start brief says.
type firstMessage func(tc *taskCtx, sb model.AdeTaskBranch, path string) (text string, briefed bool)

// StartAdHoc opens an agent session on the branch's worktree with no first message.
func (b *TaskBoard) StartAdHoc(ctx context.Context, args adewire.StartAdHocArgs) (adewire.Launch, error) {
	return b.startBranch(ctx, args.BranchID, opAdHoc, func(*taskCtx) string { return args.Provider }, noFirstMessage)
}

// startBranch holds every Start rule; provider names the agent ("" is the Agent setting), message
// supplies the first prompt once the worktree is ready.
func (b *TaskBoard) startBranch(ctx context.Context, branchID, kind string, provider func(tc *taskCtx) string, message firstMessage) (adewire.Launch, error) {
	tr, err := b.tracker()
	if err != nil {
		return adewire.Launch{}, err
	}
	sb, err := b.deps.Tasks.GetBranch(branchID)
	if err != nil {
		return adewire.Launch{}, err
	}
	if err := b.provisionBefore(ctx, sb, func(tc *taskCtx, sb model.AdeTaskBranch) error {
		return b.startRefusal(tr, tc, sb)
	}); err != nil {
		return adewire.Launch{}, err
	}
	mu := b.taskMu(sb.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.loadTaskCtx(sb.TaskID)
	if err != nil {
		return adewire.Launch{}, err
	}
	if sb, _ = tc.branch(branchID); sb.ID == "" {
		return adewire.Launch{}, invalid("branch %s is not on a live task", branchID)
	}
	return b.startBranchLocked(ctx, tr, tc, sb, kind, provider, message)
}

// startBranchLocked is startBranch after the task lock: the caller holds it and loaded tc.
func (b *TaskBoard) startBranchLocked(ctx context.Context, tr *Tracker, tc *taskCtx, sb model.AdeTaskBranch, kind string, provider func(tc *taskCtx) string, message firstMessage) (adewire.Launch, error) {
	if err := b.checkRowFree(tr, tc, sb); err != nil {
		return adewire.Launch{}, err
	}
	return b.launchOnBranchLocked(ctx, tr, tc, sb, kind, provider, message)
}

// checkRowFree refuses a row that already hosts or is about to host a session.
func (b *TaskBoard) checkRowFree(tr *Tracker, tc *taskCtx, sb model.AdeTaskBranch) error {
	if open, err := b.runningTUI(func(s model.AdeSession) bool { return s.BranchID == sb.ID }); err != nil {
		return err
	} else if open != nil {
		return invalid("a session is already open on %s", cmpNonEmpty(sb.Name, b.repoNick(tc, sb)))
	}
	if tr.hasPending(func(p pendingIntent) bool { return p.BranchID == sb.ID }) {
		return invalid("a launch is already starting on %s", cmpNonEmpty(sb.Name, b.repoNick(tc, sb)))
	}
	return nil
}

// startRefusal is every check a start makes before its worktree step, in order.
func (b *TaskBoard) startRefusal(tr *Tracker, tc *taskCtx, sb model.AdeTaskBranch) error {
	if err := b.checkRowFree(tr, tc, sb); err != nil {
		return err
	}
	if err := b.checkSingleOrchestrator(tr, tc, sb.TaskID); err != nil {
		return err
	}
	return b.checkNoClaim(sb)
}

// launchOnBranchLocked is the rest of Start once the row is free to host a session.
func (b *TaskBoard) launchOnBranchLocked(ctx context.Context, tr *Tracker, tc *taskCtx, sb model.AdeTaskBranch, kind string, provider func(tc *taskCtx) string, message firstMessage) (adewire.Launch, error) {
	if err := b.checkSingleOrchestrator(tr, tc, sb.TaskID); err != nil {
		return adewire.Launch{}, err
	}
	if err := b.checkNoClaim(sb); err != nil {
		return adewire.Launch{}, err
	}
	path, name, err := b.launchGate(ctx, tc, sb)
	if err != nil {
		return adewire.Launch{}, err
	}
	sb.Name = name
	if err := b.checkNoClaim(sb); err != nil {
		return adewire.Launch{}, err
	}
	text, briefed := message(tc, sb, path)
	launch, err := b.prepareWithGrant(ctx, tr, tc, PrepareArgs{TaskID: tc.task.ID, BranchID: sb.ID, Cwd: path, Message: text, Briefed: briefed, Provider: provider(tc)}, kind)
	if err == nil {
		b.resetRestarts(sb.TaskID)
	}
	return launch, err
}

// checkSingleOrchestrator refuses a second unnamed session: a task has one orchestrator, whichever
// branch it runs in.
func (b *TaskBoard) checkSingleOrchestrator(tr *Tracker, tc *taskCtx, taskID string) error {
	open, err := b.runningTUI(func(s model.AdeSession) bool { return s.TaskID == taskID && orchestratorSession(s) })
	if err != nil {
		return err
	}
	where := ""
	switch {
	case open != nil:
		where = open.BranchID
	case tr.hasPending(func(p pendingIntent) bool {
		if p.TaskID != taskID || p.Name != "" {
			return false
		}
		where = p.BranchID
		return true
	}):
	default:
		return nil
	}
	if sb, _ := tc.branch(where); sb.Name != "" {
		return invalid("the orchestrator is already running in %s; open it", sb.Name)
	}
	return invalid("the orchestrator is already running; open it")
}

// checkNoClaim refuses a session on a worktree a script run is working in.
func (b *TaskBoard) checkNoClaim(sb model.AdeTaskBranch) error {
	if name := b.claimOn(sb.ID); name != "" {
		return invalid("script run %s is running in %s", name, sb.Name)
	}
	return nil
}

func (b *TaskBoard) Send(_ context.Context, args adewire.SendArgs) error {
	tr, err := b.tracker()
	if err != nil {
		return err
	}
	rec, err := b.deps.Sessions.Get(args.SessionID)
	if err != nil {
		return err
	}
	if rec == nil || rec.TaskID == "" {
		return ErrSessionNotFound
	}
	return tr.Send(args.SessionID, args.Message)
}

// TUISession returns a task session row, nil when absent or not a task session.
func (b *TaskBoard) TUISession(sessionID string) (*model.AdeSession, error) {
	rec, err := b.deps.Sessions.Get(sessionID)
	if err != nil || rec == nil || rec.TaskID == "" {
		return nil, err
	}
	return rec, nil
}

// roleOf is the grant role of a launch: a named (spawned) session is a step agent; any other task
// session is the task's orchestrator.
func roleOf(name string) string {
	if name != "" {
		return agentmcp.RoleStep
	}
	return agentmcp.RoleOrchestrator
}
