package ade

import (
	"context"
	"errors"
	"slices"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/agentcfg"
	"github.com/kirathecat/kira-studio/internal/harness"
)

func (b *TaskBoard) taskMu(id string) *sync.Mutex {
	return b.taskMus.get(id)
}

// releaseTask drops the lock entry of a task that left the board; a late waiter on the old lock
// fails on the archived task before it writes.
func (b *TaskBoard) releaseTask(id string) {
	b.taskMus.drop(id)
}

// taskCtx is a task with its live branches.
type taskCtx struct {
	task     model.AdeTask
	branches []model.AdeTaskBranch
	mine     []mineBranch
	nick     map[string]string // nickname by code repo id, else name
}

type mineBranch struct{ ID, Nick string }

func (tc *taskCtx) branch(id string) (model.AdeTaskBranch, bool) {
	for _, br := range tc.branches {
		if br.ID == id {
			return br, true
		}
	}
	return model.AdeTaskBranch{}, false
}

func (b *TaskBoard) loadTaskCtx(taskID string) (*taskCtx, error) {
	task, err := b.deps.Tasks.GetTask(taskID)
	if err != nil {
		return nil, err
	}
	if task.ArchivedAt != nil {
		return nil, invalid("task %s is archived", taskID)
	}
	// Only this task's rows: no space-wide branch scan per context.
	branches, err := b.deps.Tasks.BranchesOfTask(taskID)
	if err != nil {
		return nil, err
	}
	branches = slices.DeleteFunc(branches, func(br model.AdeTaskBranch) bool { return br.ArchivedAt != nil }) // detached rows
	nick, err := b.repoNicks()
	if err != nil {
		return nil, err
	}
	return b.buildTaskCtx(task, spaceFacts{branches: map[string][]model.AdeTaskBranch{taskID: branches}, nick: nick})
}

// spaceFacts holds space-wide reads (live branches, nicknames); callers building many contexts load
// it once.
type spaceFacts struct {
	branches map[string][]model.AdeTaskBranch
	nick     map[string]string
}

func (b *TaskBoard) buildTaskCtx(task model.AdeTask, f spaceFacts) (*taskCtx, error) {
	tc := &taskCtx{task: task, nick: f.nick, branches: f.branches[task.ID]}
	for _, br := range tc.branches {
		if br.Kind == model.AdeBranchKindMine {
			tc.mine = append(tc.mine, mineBranch{ID: br.ID, Nick: tc.nick[br.CodeRepoID]})
		}
	}
	return tc, nil
}

func cmpNonEmpty(a, b string) string {
	if a != "" {
		return a
	}
	return b
}

func (b *TaskBoard) notifySessions() {
	if b.deps.OnSessions != nil {
		b.deps.OnSessions()
	}
}

// hermetic is the agent.hermetic setting for one launch; on without a reader.
func (b *TaskBoard) hermetic() bool { return b.deps.Hermetic == nil || b.deps.Hermetic() }

// agentFor returns the provider that ran the conversation id continues, else the active one for "".
func (b *TaskBoard) agentFor(id string) (harness.Provider, error) {
	if id == "" {
		return b.deps.Agent.Active(), nil
	}
	return b.deps.Agent.For(id)
}

// RetrySetup reruns a failed prepare script.
func (b *TaskBoard) RetrySetup(ctx context.Context, branchID string) error {
	sb, err := b.deps.Tasks.GetBranch(branchID)
	if err != nil {
		return err
	}
	mu := b.taskMu(sb.TaskID)
	mu.Lock()
	defer mu.Unlock()
	setup, err := b.deps.Tasks.GetSetup(branchID)
	if err != nil {
		return err
	}
	if setup == nil || setup.State != model.AdeSetupFailed {
		return invalid("only a failed worktree setup can be retried")
	}
	return b.rerunSetup(ctx, sb)
}

// rerunSetup runs a row's prepare script again in its worktree, creating the worktree if gone.
func (b *TaskBoard) rerunSetup(ctx context.Context, sb model.AdeTaskBranch) error {
	if sb.Name == "" {
		return invalid("the branch is not created yet")
	}
	rec, err := b.deps.CodeRepos.Get(sb.CodeRepoID)
	if err != nil {
		return err
	}
	if rec == nil {
		return invalid("code repo %s not found", sb.CodeRepoID)
	}
	path, err := b.worktreeOf(ctx, sb)
	if err != nil {
		return err
	}
	if path == "" {
		if sb.Kind == model.AdeBranchKindReview {
			return errReviewUnprepared(sb)
		}
		res, err := b.ensureWorktree(ctx, *rec, sb, newBranchName{})
		if err != nil {
			return err
		}
		path = res.Path
	}
	return b.startSetup(*rec, sb, sb.Name, path)
}

// ReadLog returns a page of a setup log, readable while it is still being written.
func (b *TaskBoard) ReadLog(_ context.Context, args adewire.ReadLogArgs) (adewire.LogPage, error) {
	if args.Kind != repos.AdeLogSetup {
		return adewire.LogPage{}, invalid("kind must be setup")
	}
	page, err := b.deps.Logs.Page(args.Kind, args.ID, args.AfterSeq)
	if err != nil {
		return adewire.LogPage{}, err
	}
	out := adewire.LogPage{Kind: args.Kind, ID: args.ID, Chunks: toWireChunks(page.Chunks), NextSeq: page.NextSeq, Truncated: page.Truncated}
	setup, err := b.deps.Tasks.GetSetup(args.ID)
	if err != nil {
		return adewire.LogPage{}, err
	}
	out.Done = setup == nil || setup.State != model.AdeSetupRunning
	return out, nil
}

// Sessions lists the v2 task sessions, running first.
func (b *TaskBoard) Sessions(_ context.Context) (adewire.SessionsResult, error) {
	rows, err := b.deps.Sessions.ListTask()
	if err != nil {
		return adewire.SessionsResult{}, err
	}
	out := adewire.SessionsResult{Sessions: make([]adewire.Session, len(rows))}
	for i, s := range rows {
		out.Sessions[i] = toWireSession(s)
		if s.Mode == model.AdeSessionModeTUI && s.State == model.AdeSessionStateRunning && b.deps.Tracker != nil {
			out.Sessions[i].Background = b.deps.Tracker.Background(s.ID)
			if tool, at := b.deps.Tracker.LastTool(s.ID); tool != "" {
				out.Sessions[i].LastTool, out.Sessions[i].LastToolAt = tool, at
			}
		}
	}
	b.badgeSessions(out.Sessions)
	b.sessionWaits(out.Sessions)
	return out, nil
}

// SessionLastMessage is the session's whole stored reply, empty before any.
func (b *TaskBoard) SessionLastMessage(_ context.Context, sessionID string) (adewire.SessionLastMessageResult, error) {
	text, at, found, err := b.deps.Sessions.LastMessage(sessionID)
	if err != nil {
		return adewire.SessionLastMessageResult{}, err
	}
	if !found {
		return adewire.SessionLastMessageResult{}, ErrSessionNotFound
	}
	return adewire.SessionLastMessageResult{Text: text, At: at, Cut: harness.WasCut(text, harness.MaxReplyBytes)}, nil
}

// MarkSessionSeen clears a session's unseen marker and tells the windows when it changed.
func (b *TaskBoard) MarkSessionSeen(_ context.Context, sessionID string) (bool, error) {
	changed, err := b.deps.Sessions.ClearUnseen(sessionID)
	if err != nil {
		return false, err
	}
	if changed {
		b.notifySessions()
	}
	return changed, nil
}

func toWireSession(s model.AdeSession) adewire.Session {
	w := adewire.Session{
		ID: s.ID, AgentSessionID: s.AgentSessionID, Provider: s.Provider, Mode: s.Mode, State: s.State, TerminalID: s.TerminalID,
		TaskID: s.TaskID, BranchID: s.BranchID, Resumes: s.Resumes,
		Cwd: s.Cwd, StartedAt: s.StartedAt, LastActiveAt: s.LastActiveAt, Unseen: s.UnseenAt > 0,
		LastTool: s.LastTool, LastToolAt: s.LastToolAt,
		LastMessage: harness.TruncateMessage(s.LastMessage), LastMessageAt: s.LastMessageAt,
	}
	return w
}

func (b *TaskBoard) prepareApp(ctx context.Context, l agentcfg.Launch) (agentcfg.Prepared, error) {
	if b.deps.AgentConfig == nil {
		return agentcfg.Prepared{Release: func() {}}, nil
	}
	return b.deps.AgentConfig(ctx, l)
}

var errHostStopped = errors.New("the host stopped while the setup was in progress")

const maxChildTasks = 100
