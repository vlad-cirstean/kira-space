package bridge

import (
	"context"
	"encoding/json"
	"errors"
	"regexp"
	"strconv"
	"strings"
	"unicode"
	"unicode/utf8"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appcore"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/codeworkspace"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/appsettings"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/shell"
	"github.com/kirathecat/kira-studio/internal/terminal"
)

const (
	adeTaskMaxColor    = 20
	adeTaskMaxRepoIDs  = 64
	adeTaskMaxPlanKeys = 10_000
	adeMaxYamlBytes    = 1 << 20
	adeMaxPathBytes    = 4096
)

// AdeTaskService is the ADE task surface: board, task/plan/backlog writes, workflow/repo reads,
// runs.
type AdeTaskService struct {
	Engine *ade.TaskBoard
	// Registry, Emit and FocusWindow serve FocusSession; nil in a fixture that never calls it. Func
	// fields add nothing to the bound surface.
	Registry    *terminal.Registry
	Emit        appcore.Emitter
	FocusWindow func(key string) bool
	// Hosts validates pasted issue and change-request links.
	Hosts *githost.Registry
	// OpenWindow, CloseWindow and SetWindowTitle serve review windows.
	OpenWindow     func(rec shell.WindowRecord)
	CloseWindow    func(key string) bool
	SetWindowTitle func(key, title string)
	// Revealer and Editor serve the task file view's Reveal and Open in VS Code; nil without them.
	Revealer TaskRevealer
	Editor   EditorLauncher
}

// AdeTaskOpenSession is FocusSession's emit half, addressed to the window just brought forward.
func AdeTaskOpenSession(e appcore.Emitter, windowKey string, payload adewire.OpenSessionEvent) {
	e.EmitTo(windowKey, adewire.ChannelOpenSession, payload)
}

// AdeTaskBoardChanged is TaskBoard.OnBoard's target: every window re-fetches Board.
func AdeTaskBoardChanged(ev *Events, payload adewire.BoardChangedEvent) {
	ev.emit.Emit(adewire.ChannelBoard, payload)
}

// AdeTaskUpdatesChanged is TaskBoard.OnUpdates' target: every window re-fetches TrackedUpdates.
func AdeTaskUpdatesChanged(ev *Events) { ev.Broadcast(adewire.ChannelUpdates) }

// AdeTaskRunsChanged is TaskBoard.OnRuns' target: the changed runs ride the event.
func AdeTaskRunsChanged(ev *Events, payload adewire.RunsChangedEvent) {
	ev.emit.Emit(adewire.ChannelRuns, payload)
}

// AdeTaskLogAppended is TaskBoard.OnLog's target: one stored batch of log chunks.
func AdeTaskLogAppended(ev *Events, payload adewire.LogEvent) {
	ev.emit.Emit(adewire.ChannelLog, payload)
}

// AdeTaskReviewChanged is TaskBoard.OnReview's target: the review of one branch changed.
func AdeTaskReviewChanged(ev *Events, payload adewire.ReviewEvent) {
	ev.emit.Emit(adewire.ChannelReview, payload)
}

// adeReviewNoteMax bounds the note of FinishReview, in runes.
const adeReviewNoteMax = 2000

// AdeTaskSessionsChanged is TaskBoard.OnSessions' target: payload-free.
func AdeTaskSessionsChanged(ev *Events) { ev.Broadcast(adewire.ChannelSessions) }

// AdeTaskWorkflowsChanged is TaskBoard.OnWorkflows' target: payload-free.
func AdeTaskWorkflowsChanged(ev *Events) { ev.Broadcast(adewire.ChannelWorkflows) }

// AdeTaskReposChanged is TaskBoard.OnRepos' target: payload-free.
func AdeTaskReposChanged(ev *Events) { ev.Broadcast(adewire.ChannelRepos) }

// adeTaskCatalog maps sentinels a person can meet to wire code and catalog text; caller-bug
// sentinels are in adeTaskContract.
var adeTaskCatalog = []struct {
	err  error
	code ipcerr.Code
	key  string
}{
	{ade.ErrStale, ipcerr.CodeConflict, "backend.space.ade.taskMoved.body"},
	{ade.ErrPlanChanged, ipcerr.CodeConflict, "backend.space.ade.planChanged.body"},
	{gitsession.ErrRangedMarkOnNonText, ipcerr.CodeBadRequest, "backend.space.gitrpc.rangedMarkNeedsText.body"},
	{gitsession.ErrCommentNotText, ipcerr.CodeBadRequest, "backend.space.gitrpc.commentNeedsText.body"},
	{gitsession.ErrCommentRangeOutOfFile, ipcerr.CodeBadRequest, "backend.space.gitrpc.commentRangePastEnd.body"},
	{ade.ErrWorkingChanged, ipcerr.CodeConflict, "backend.space.ade.workingChanged.body"},
	{ade.ErrWorkflowChanged, ipcerr.CodeConflict, "backend.space.ade.workflowChanged.body"},
	{ade.ErrSetupPending, ipcerr.CodePreparing, "backend.space.ade.setupPending.body"},
	{ade.ErrTaskNoRepo, ipcerr.CodeTaskNoRepo, "backend.space.ade.taskNoRepo.body"},
	{repos.ErrBranchOnTask, ipcerr.CodeConflict, "backend.space.ade.branchOnTask.body"},
	{repos.ErrDraftInRepo, ipcerr.CodeConflict, "backend.space.ade.draftInRepo.body"},
	{ade.ErrSessionRunning, ipcerr.CodeConflict, "backend.space.ade.sessionRunning.body"},
	{ade.ErrSessionNotRunning, ipcerr.CodeConflict, "backend.space.ade.sessionNotRunning.body"},
	{ade.ErrResumeCwdNotDir, ipcerr.CodeConflict, "backend.space.ade.resumeCwdNotDir.body"},
	{repos.ErrTaskNotFound, ipcerr.CodeNotFound, "backend.space.ade.taskNotFound.body"},
	{repos.ErrBranchMissing, ipcerr.CodeNotFound, "backend.space.ade.branchMissing.body"},
	{repos.ErrRunNotFound, ipcerr.CodeNotFound, "backend.space.ade.runNotFound.body"},
	{ade.ErrSessionNotFound, ipcerr.CodeNotFound, "backend.space.ade.sessionNotFound.body"},
	{repos.ErrChildParent, ipcerr.CodeBadRequest, "backend.space.ade.childParent.body"},
	{ade.ErrHandoverChanged, ipcerr.CodeConflict, "backend.space.ade.handoverChanged.body"},
	{ade.ErrHandoverReadOnly, ipcerr.CodeBadRequest, "backend.space.ade.handoverReadOnly.body"},
	{ade.ErrNoMainWorktree, ipcerr.CodeNotFound, "backend.space.ade.files.noMainWorktree.body"},
	{ade.ErrBadPath, ipcerr.CodeBadRequest, "backend.space.ade.files.badPath.body"},
	{ade.ErrTargetMissing, ipcerr.CodeNotFound, "backend.space.ade.files.targetMissing.body"},
	{harness.ErrProviderGone, ipcerr.CodeConflict, "backend.core.agent.providerGone.body"},
}

var adeTaskContract = []error{repos.ErrReviewKind, ade.ErrSessionWrongTask, ade.ErrCommandMismatch}

// adeTaskError maps store and engine sentinels to wire codes.
func adeTaskError(err error) error {
	if err == nil {
		return nil
	}
	var loses *ade.SwitchLosesWorkError
	if errors.As(err, &loses) {
		e := ipcerr.T(ipcerr.CodeConflict, "backend.space.ade.workflowSwitchLoses.body",
			map[string]string{"runs": strconv.Itoa(loses.Runs), "logs": strconv.Itoa(loses.Logs)})
		// The counts asked about travel back with the confirmation.
		e.Details = json.RawMessage(`{"runs":` + strconv.Itoa(loses.Runs) + `,"logs":` + strconv.Itoa(loses.Logs) + `}`)
		return e
	}
	for _, c := range adeTaskCatalog {
		if errors.Is(err, c.err) {
			return ipcerr.T(c.code, c.key, nil)
		}
	}
	if errors.Is(err, repos.ErrTaskUnnamed) || errors.Is(err, repos.ErrStatusSet) || errors.Is(err, repos.ErrStatusUnknown) {
		return ipcerr.BadRequest(err.Error())
	}
	if errors.Is(err, ade.ErrInvalidInput) {
		// The detail is an actionable refusal (a cycle, a missing base), not a bug.
		return ipcerr.BadRequest(strings.TrimPrefix(err.Error(), ade.ErrInvalidInput.Error()+": "))
	}
	for _, c := range adeTaskContract {
		if errors.Is(err, c) {
			return ipcerr.Contract("%s", err.Error())
		}
	}
	return ipcerr.Wrap(err)
}

const adeTaskMaxItemKeys = 64

var adeTrackedItemKeyRe = regexp.MustCompile(`^(cr:[A-Za-z0-9_-]{1,64}|branch:[A-Za-z0-9_-]{1,64})$`)

var adeWorkflowIDRe = regexp.MustCompile(`^[a-z0-9_-]{1,64}$`)

// validateAdeFromStep checks the optional stale-guard step id.
func validateAdeFromStep(id string) error {
	if id == "" {
		return nil
	}
	return validateAdeItemID(id, "fromStepId")
}

func adeTaskInvalid(msg string) error { return ipcerr.Contract("%s", msg) }

func validateAdeTaskID(value, field string) error { return validateAdeItemID(value, field) }

func validateAdeTaskJira(j *adewire.Jira) error {
	if j == nil {
		return nil
	}
	return validateAdeJira(j.Key, j.URL)
}

func validateAdeTaskRepoIDs(ids []string) error {
	if len(ids) > adeTaskMaxRepoIDs {
		return adeTaskInvalid("codeRepoIds is too long")
	}
	for _, id := range ids {
		if err := validateAdeItemID(id, "codeRepoIds"); err != nil {
			return err
		}
	}
	return nil
}

func validateCreateTask(a adewire.CreateTaskArgs) error {
	if err := validateAdeName(a.Title, "title"); err != nil {
		return err
	}
	if err := validateAdeTaskJira(a.Jira); err != nil {
		return err
	}
	if len(a.LinkText) > adeMaxURLBytes {
		return ipcerr.T(ipcerr.CodeBadRequest, "backend.space.ade.urlTooLong.body", nil)
	}
	if err := validateAdeURL(a.HostURL, "hostUrl"); err != nil {
		return err
	}
	if err := validateAdeNotes(a.Notes); err != nil {
		return err
	}
	if len(a.WorkflowID) > adeMaxBranchBytes {
		return adeTaskInvalid("workflowId is too long")
	}
	if len(a.Bases) > adeTaskMaxRepoIDs {
		return adeTaskInvalid("bases is too long")
	}
	for id, c := range a.Bases {
		if err := validateAdeItemID(id, "bases"); err != nil {
			return err
		}
		if err := validateAdeBaseChoice(c, "bases"); err != nil {
			return err
		}
	}
	if a.Day != nil {
		if err := validateAdeISODate(*a.Day); err != nil {
			return err
		}
	}
	return validateAdeTaskRepoIDs(a.CodeRepoIDs)
}

// validateAdeBaseChoice checks a base choice: optional branch name and planner branch id.
func validateAdeBaseChoice(c adewire.BaseChoice, field string) error {
	if c.Ref != "" {
		if err := validateAdeBranchName(c.Ref, field+".ref"); err != nil {
			return err
		}
	}
	if c.BranchID != "" {
		return validateAdeItemID(c.BranchID, field+".branchId")
	}
	return nil
}

func validateAdeOnto(a adewire.OntoArgs) error {
	if err := validateAdeItemID(a.BranchID, "branchId"); err != nil {
		return err
	}
	if a.QueueWith != "" {
		if err := validateAdeItemID(a.QueueWith, "queueWith"); err != nil {
			return err
		}
		if a.Onto != nil {
			return adeTaskInvalid("onto and queueWith are mutually exclusive")
		}
	}
	if a.Onto != nil {
		return validateAdeBaseChoice(*a.Onto, "onto")
	}
	return nil
}

func validateUpdateTask(a adewire.UpdateTaskArgs) error {
	if err := validateAdeTaskID(a.TaskID, "taskId"); err != nil {
		return err
	}
	p := a.Patch
	if p.Title != nil {
		if err := validateAdeName(*p.Title, "title"); err != nil {
			return err
		}
	}
	if err := validateAdeTaskJira(p.Jira); err != nil {
		return err
	}
	if p.HostURL != nil {
		if err := validateAdeURL(*p.HostURL, "hostUrl"); err != nil {
			return err
		}
	}
	if p.Est != nil {
		if err := validateAdeEst(*p.Est); err != nil {
			return err
		}
	}
	if p.Color != nil && (*p.Color < 0 || *p.Color >= adeTaskMaxColor) {
		return adeTaskInvalid("color is out of range")
	}
	if p.Kind != nil && *p.Kind != "task" && *p.Kind != "parked" {
		return adeTaskInvalid("kind must be task or parked")
	}
	if p.StatusID != nil && !model.ValidAdeStatusID(*p.StatusID) {
		return adeTaskInvalid("statusId is not a status id")
	}
	return nil
}

func validateSaveStatuses(a adewire.SaveStatusesArgs) error {
	if len(a.Statuses) < model.AdeStatusMin || len(a.Statuses) > model.AdeStatusMax {
		return adeTaskInvalid("statuses must hold 1 to 20 entries")
	}
	for _, st := range a.Statuses {
		if err := (model.AdeTaskStatus{ID: st.ID, Name: strings.TrimSpace(st.Name), Color: st.Color}).Validate(); err != nil {
			return adeTaskInvalid(err.Error())
		}
	}
	for _, id := range []string{a.Defaults.New, a.Defaults.Step, a.Defaults.Review, a.Defaults.Finished} {
		if id != "" && !model.ValidAdeStatusID(id) {
			return adeTaskInvalid("defaults must name status ids")
		}
	}
	if a.Defaults.New == "" {
		return adeTaskInvalid("new tasks need a status")
	}
	if len(a.Reassign) > model.AdeStatusMax {
		return adeTaskInvalid("reassign is too long")
	}
	for from, to := range a.Reassign {
		if !model.ValidAdeStatusID(from) || !model.ValidAdeStatusID(to) {
			return adeTaskInvalid("reassign must map status ids to status ids")
		}
	}
	return nil
}

func validateSetPlan(a adewire.SetPlanArgs) error {
	if len(a.Order) > adeTaskMaxPlanKeys || len(a.Days) > adeTaskMaxPlanKeys {
		return adeTaskInvalid("plan is too large")
	}
	if a.Rev == "" {
		return adeTaskInvalid("rev is required")
	}
	for _, id := range a.Order {
		if err := validateAdeTaskID(id, "order"); err != nil {
			return err
		}
	}
	for id, day := range a.Days {
		if err := validateAdeTaskID(id, "days"); err != nil {
			return err
		}
		if day != nil {
			if err := validateAdeISODate(*day); err != nil {
				return err
			}
		}
	}
	return nil
}

func (s *AdeTaskService) Board(ctx context.Context) (adewire.Board, error) {
	ctx = adeUserCtx(ctx)
	b, err := s.Engine.Board(ctx)
	return b, adeTaskError(err)
}

// History reads the archived tasks apart from the board.
func (s *AdeTaskService) History(_ context.Context) (adewire.HistoryResult, error) {
	r, err := s.Engine.History()
	return r, adeTaskError(err)
}

func (s *AdeTaskService) ChangeRequests(ctx context.Context) (adewire.ChangeRequestsResult, error) {
	ctx = adeUserCtx(ctx)
	r, err := s.Engine.ChangeRequests(ctx)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) TrackedUpdates(ctx context.Context) (adewire.TrackedUpdatesResult, error) {
	ctx = adeUserCtx(ctx)
	r, err := s.Engine.TrackedUpdates(ctx)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) MarkTrackedSeen(ctx context.Context, args adewire.MarkTrackedSeenArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return err
	}
	if len(args.ItemKeys) > adeTaskMaxItemKeys {
		return adeTaskInvalid("itemKeys: too many")
	}
	for _, k := range args.ItemKeys {
		if !adeTrackedItemKeyRe.MatchString(k) {
			return adeTaskInvalid("itemKeys: invalid key")
		}
	}
	return adeTaskError(s.Engine.MarkTrackedSeen(ctx, args))
}

func (s *AdeTaskService) Refresh(ctx context.Context, args adewire.RefreshArgs) (adewire.RefreshResult, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskRepoIDs(args.CodeRepoIDs); err != nil {
		return adewire.RefreshResult{}, err
	}
	r, err := s.Engine.Refresh(ctx, args.CodeRepoIDs)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) ForcePush(ctx context.Context, args adewire.BranchArgs) (adewire.ForcePushResult, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.BranchID, "branchId"); err != nil {
		return adewire.ForcePushResult{}, err
	}
	r, err := s.Engine.ForcePush(ctx, args.BranchID)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) CandidateBranches(ctx context.Context, args adewire.CandidateBranchesArgs) (adewire.CandidateBranchesResult, error) {
	ctx = adeUserCtx(ctx)
	if args.CodeRepoID != "" {
		if err := validateAdeItemID(args.CodeRepoID, "codeRepoId"); err != nil {
			return adewire.CandidateBranchesResult{}, err
		}
	}
	r, err := s.Engine.CandidateBranches(ctx, args.CodeRepoID)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) Workflows(ctx context.Context) (adewire.WorkflowsResult, error) {
	ctx = adeUserCtx(ctx)
	r, err := s.Engine.Workflows(ctx)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) Repos(ctx context.Context) (adewire.ReposResult, error) {
	ctx = adeUserCtx(ctx)
	r, err := s.Engine.Repos(ctx)
	return r, adeTaskError(err)
}

// HostProviders lists the registered code host providers, for the phone's link labels.
func (s *AdeTaskService) HostProviders(context.Context) (githost.Providers, error) {
	return githost.Providers{Providers: s.Hosts.Infos()}, nil
}

// validateHostLink refuses a non-empty value no registered provider recognises as a link.
func (s *AdeTaskService) validateHostLink(raw string) error {
	if strings.TrimSpace(raw) == "" {
		return nil
	}
	if _, ok := s.Hosts.ParseLink(raw); ok {
		return nil
	}
	return ipcerr.T(ipcerr.CodeBadRequest, "backend.space.gitHost.notLink.error", map[string]string{"links": s.Hosts.LinkLabels()})
}

func (s *AdeTaskService) CreateTask(ctx context.Context, args adewire.CreateTaskArgs) (adewire.Task, error) {
	ctx = adeUserCtx(ctx)
	if err := validateCreateTask(args); err != nil {
		return adewire.Task{}, err
	}
	if err := s.validateHostLink(args.HostURL); err != nil {
		return adewire.Task{}, err
	}
	t, err := s.Engine.CreateTask(ctx, args)
	return t, adeTaskError(err)
}

func (s *AdeTaskService) UpdateTask(ctx context.Context, args adewire.UpdateTaskArgs) (adewire.Task, error) {
	ctx = adeUserCtx(ctx)
	if err := validateUpdateTask(args); err != nil {
		return adewire.Task{}, err
	}
	if args.Patch.HostURL != nil {
		if err := s.validateHostLink(*args.Patch.HostURL); err != nil {
			return adewire.Task{}, err
		}
	}
	t, err := s.Engine.UpdateTask(ctx, args)
	return t, adeTaskError(err)
}

// SaveStatuses rewrites the status set; tasks on a removed status move to its reassign target.
func (s *AdeTaskService) SaveStatuses(ctx context.Context, args adewire.SaveStatusesArgs) (adewire.SaveStatusesResult, error) {
	ctx = adeUserCtx(ctx)
	if err := validateSaveStatuses(args); err != nil {
		return adewire.SaveStatusesResult{}, err
	}
	res, err := s.Engine.SaveStatuses(ctx, args)
	return res, adeTaskError(err)
}

func (s *AdeTaskService) AddTaskRepo(ctx context.Context, args adewire.AddTaskRepoArgs) (adewire.Branch, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.Branch{}, err
	}
	if err := validateAdeTaskID(args.CodeRepoID, "codeRepoId"); err != nil {
		return adewire.Branch{}, err
	}
	if args.Base != nil {
		if err := validateAdeBaseChoice(*args.Base, "base"); err != nil {
			return adewire.Branch{}, err
		}
	}
	br, err := s.Engine.AddTaskRepo(ctx, args)
	return br, adeTaskError(err)
}

// RebasePreview returns the prompt Rebase would send, its stack and blockers.
func (s *AdeTaskService) RebasePreview(ctx context.Context, args adewire.OntoArgs) (adewire.RebasePreview, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeOnto(args); err != nil {
		return adewire.RebasePreview{}, err
	}
	p, err := s.Engine.RebasePreview(ctx, args)
	return p, adeTaskError(err)
}

func (s *AdeTaskService) Rebase(ctx context.Context, args adewire.RebaseArgs) (adewire.RebaseStart, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeOnto(adewire.OntoArgs{BranchID: args.BranchID, Onto: args.Onto, QueueWith: args.QueueWith}); err != nil {
		return adewire.RebaseStart{}, err
	}
	if len(args.Message) > adeMaxMessageBytes {
		return adewire.RebaseStart{}, adeMessageTooLong()
	}
	r, err := s.Engine.Rebase(ctx, args)
	return r, adeTaskError(err)
}

// AskOrchestrator posts a rebase, queue or base-change request to the task's orchestrator.
func (s *AdeTaskService) AskOrchestrator(ctx context.Context, args adewire.AskArgs) (adewire.AskResult, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeOnto(adewire.OntoArgs{BranchID: args.BranchID, Onto: args.Onto, QueueWith: args.QueueWith}); err != nil {
		return adewire.AskResult{}, err
	}
	if len(args.Message) > adeMaxMessageBytes {
		return adewire.AskResult{}, adeMessageTooLong()
	}
	r, err := s.Engine.AskOrchestrator(ctx, args)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) AbortRebase(ctx context.Context, args adewire.BranchArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.AbortRebase(ctx, args))
}

func (s *AdeTaskService) SetBranchBase(ctx context.Context, args adewire.SetBranchBaseArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return err
	}
	if err := validateAdeBaseChoice(args.Base, "base"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.SetBranchBase(ctx, args))
}

func (s *AdeTaskService) SetTaskBranch(ctx context.Context, args adewire.SetTaskBranchArgs) (adewire.Branch, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return adewire.Branch{}, err
	}
	if err := validateAdeBranchName(args.Name, "name"); err != nil {
		return adewire.Branch{}, err
	}
	br, err := s.Engine.SetTaskBranch(ctx, args)
	return br, adeTaskError(err)
}

func (s *AdeTaskService) UpdateTaskRepo(ctx context.Context, args adewire.UpdateTaskRepoArgs) (adewire.Branch, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return adewire.Branch{}, err
	}
	if err := validateAdeItemID(args.CodeRepoID, "codeRepoId"); err != nil {
		return adewire.Branch{}, err
	}
	br, err := s.Engine.UpdateTaskRepo(ctx, args)
	return br, adeTaskError(err)
}

func (s *AdeTaskService) RemoveTaskBranch(ctx context.Context, args adewire.RemoveTaskRowArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.RemoveTaskBranch(ctx, args))
}

// RemoveTaskRepo detaches a row, its branch included.
func (s *AdeTaskService) RemoveTaskRepo(ctx context.Context, args adewire.RemoveTaskRowArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.RemoveTaskRepo(ctx, args))
}

// RepoBranches lists the bases the picker offers for a repo.
func (s *AdeTaskService) RepoBranches(ctx context.Context, args adewire.RepoBranchesArgs) (adewire.RepoBranches, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.CodeRepoID, "codeRepoId"); err != nil {
		return adewire.RepoBranches{}, err
	}
	if args.BranchID != "" {
		if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
			return adewire.RepoBranches{}, err
		}
	}
	r, err := s.Engine.RepoBranches(ctx, args)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) AddExistingBranch(ctx context.Context, args adewire.AddExistingBranchArgs) (adewire.AddExistingBranchResult, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.CodeRepoID, "codeRepoId"); err != nil {
		return adewire.AddExistingBranchResult{}, err
	}
	if err := validateAdeBranchName(args.Name, "name"); err != nil {
		return adewire.AddExistingBranchResult{}, err
	}
	if args.TaskID != "" { // '' = new task (wire contract)
		if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
			return adewire.AddExistingBranchResult{}, err
		}
	}
	r, err := s.Engine.AddExistingBranch(ctx, args)
	return r, adeTaskError(err)
}

const adeMaxHostLinkBytes = 2048

func validateHostLinkArgs(args adewire.HostLinkArgs) (adewire.HostLinkArgs, error) {
	args.URL = strings.TrimSpace(args.URL)
	if args.URL == "" || len(args.URL) > adeMaxHostLinkBytes || strings.ContainsFunc(args.URL, unicode.IsControl) {
		return args, adeTaskInvalid("url must be a link of at most 2048 bytes")
	}
	if args.TaskID != "" {
		if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
			return args, err
		}
	}
	return args, nil
}

// ResolveHostLink names the branch a pasted link points at, changing nothing.
func (s *AdeTaskService) ResolveHostLink(ctx context.Context, args adewire.HostLinkArgs) (adewire.HostLinkTarget, error) {
	ctx = adeUserCtx(ctx)
	args, err := validateHostLinkArgs(args)
	if err != nil {
		return adewire.HostLinkTarget{}, err
	}
	r, err := s.Engine.ResolveHostLink(ctx, args)
	return r, adeTaskError(err)
}

// ReadLinkText names what a search field holds; text that is no one-line link reads as "".
func (s *AdeTaskService) ReadLinkText(ctx context.Context, args adewire.LinkTextArgs) (adewire.LinkReading, error) {
	ctx = adeUserCtx(ctx)
	if validateLinkText(args.Text) != nil {
		return adewire.LinkReading{}, nil
	}
	return s.Engine.ReadLinkText(ctx, strings.TrimSpace(args.Text)), nil
}

func (s *AdeTaskService) AddHostLink(ctx context.Context, args adewire.HostLinkArgs) (adewire.AddExistingBranchResult, error) {
	ctx = adeUserCtx(ctx)
	args, err := validateHostLinkArgs(args)
	if err != nil {
		return adewire.AddExistingBranchResult{}, err
	}
	r, err := s.Engine.AddHostLink(ctx, args)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) SetPlan(ctx context.Context, args adewire.SetPlanArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateSetPlan(args); err != nil {
		return err
	}
	return adeTaskError(s.Engine.SetPlan(ctx, args))
}

// ShelveTask moves a task onto the Later or Backlog shelf.
func (s *AdeTaskService) ShelveTask(ctx context.Context, args adewire.ShelveTaskArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return err
	}
	if args.BeforeID != "" {
		if err := validateAdeTaskID(args.BeforeID, "beforeId"); err != nil {
			return err
		}
	}
	if args.Shelf != adewire.ShelfLater && args.Shelf != adewire.ShelfBacklog {
		return adeTaskInvalid("shelf must be later or backlog")
	}
	return adeTaskError(s.Engine.ShelveTask(ctx, args))
}

func (s *AdeTaskService) CaptureTask(ctx context.Context, args adewire.CaptureTaskArgs) (adewire.Task, error) {
	ctx = adeUserCtx(ctx)
	if strings.TrimSpace(args.Title) == "" && strings.TrimSpace(args.Link) == "" {
		return adewire.Task{}, adeTaskInvalid("title is required")
	}
	if len(args.Title) > adeMaxURLBytes || len(args.Link) > adeMaxURLBytes {
		return adewire.Task{}, ipcerr.T(ipcerr.CodeBadRequest, "backend.space.ade.urlTooLong.body", nil)
	}
	if args.Day != nil {
		if err := validateAdeISODate(*args.Day); err != nil {
			return adewire.Task{}, err
		}
	}
	t, err := s.Engine.CaptureTask(ctx, args)
	return t, adeTaskError(err)
}

func (s *AdeTaskService) SetQueuedAfter(ctx context.Context, args adewire.SetQueuedAfterArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.BranchID, "branchId"); err != nil {
		return err
	}
	if args.AfterBranchID != "" {
		if err := validateAdeTaskID(args.AfterBranchID, "afterBranchId"); err != nil {
			return err
		}
	}
	return adeTaskError(s.Engine.SetQueuedAfter(ctx, args))
}

func validateAdeYaml(src string) error {
	if len(src) > adeMaxYamlBytes {
		return adeYamlTooLarge()
	}
	return nil
}

func validateAdePath(path, field string) error {
	if path == "" {
		return adeTaskInvalid(field + " is required")
	}
	if len(path) > adeMaxPathBytes || strings.ContainsRune(path, 0) {
		return adeTaskInvalid(field + " is invalid")
	}
	return nil
}

func (s *AdeTaskService) WorkflowYaml(ctx context.Context, args adewire.FileNameArgs) (adewire.WorkflowYaml, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeBranchName(args.FileName, "fileName"); err != nil {
		return adewire.WorkflowYaml{}, err
	}
	r, err := s.Engine.WorkflowYaml(ctx, args.FileName)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) ValidateWorkflowYaml(ctx context.Context, args adewire.ValidateWorkflowYamlArgs) (adewire.WorkflowValidation, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeYaml(args.Yaml); err != nil {
		return adewire.WorkflowValidation{}, err
	}
	return s.Engine.ValidateWorkflowYaml(ctx, args.Yaml), nil
}

func (s *AdeTaskService) SaveWorkflow(ctx context.Context, args adewire.SaveWorkflowArgs) (adewire.WorkflowEntry, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeBranchName(args.FileName, "fileName"); err != nil {
		return adewire.WorkflowEntry{}, err
	}
	r, err := s.Engine.SaveWorkflow(ctx, args)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) SaveWorkflowYaml(ctx context.Context, args adewire.SaveWorkflowYamlArgs) (adewire.WorkflowEntry, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeBranchName(args.FileName, "fileName"); err != nil {
		return adewire.WorkflowEntry{}, err
	}
	if err := validateAdeYaml(args.Yaml); err != nil {
		return adewire.WorkflowEntry{}, err
	}
	r, err := s.Engine.SaveWorkflowYaml(ctx, args)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) PlaybookText(ctx context.Context, args adewire.FileNameArgs) (adewire.PlaybookText, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeBranchName(args.FileName, "fileName"); err != nil {
		return adewire.PlaybookText{}, err
	}
	r, err := s.Engine.PlaybookText(ctx, args.FileName)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) SavePlaybook(ctx context.Context, args adewire.SavePlaybookArgs) (adewire.PlaybookEntry, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeBranchName(args.FileName, "fileName"); err != nil {
		return adewire.PlaybookEntry{}, err
	}
	if err := validateAdeYaml(args.Text); err != nil {
		return adewire.PlaybookEntry{}, err
	}
	r, err := s.Engine.SavePlaybook(ctx, args)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) ImportPlaybook(ctx context.Context, args adewire.ImportPlaybookArgs) (adewire.PlaybookEntry, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdePath(args.Path, "path"); err != nil {
		return adewire.PlaybookEntry{}, err
	}
	r, err := s.Engine.ImportPlaybook(ctx, args)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) NewPlaybook(ctx context.Context, args adewire.NewPlaybookArgs) (adewire.PlaybookEntry, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeName(args.Name, "name"); err != nil {
		return adewire.PlaybookEntry{}, err
	}
	r, err := s.Engine.NewPlaybook(ctx, args)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) AddFolder(ctx context.Context, args adewire.FolderArgs) (adewire.FolderImportResult, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdePath(args.Path, "path"); err != nil {
		return adewire.FolderImportResult{}, err
	}
	r, err := s.Engine.AddFolder(ctx, args.Path, args.Watch)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) SetFolderWatch(ctx context.Context, args adewire.FolderArgs) (adewire.Folder, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdePath(args.Path, "path"); err != nil {
		return adewire.Folder{}, err
	}
	r, err := s.Engine.SetFolderWatch(ctx, args.Path, args.Watch)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) SetFolderHidden(ctx context.Context, args adewire.FolderHiddenArgs) (adewire.Folder, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdePath(args.Path, "path"); err != nil {
		return adewire.Folder{}, err
	}
	r, err := s.Engine.SetFolderHidden(ctx, args.Path, args.Hidden)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) RemoveFolder(ctx context.Context, args adewire.PathArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdePath(args.Path, "path"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.RemoveFolder(ctx, args.Path))
}

func (s *AdeTaskService) RecordMerge(ctx context.Context, args adewire.RecordMergeArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return err
	}
	if err := validateAdeBranchName(args.Target, "target"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.RecordMerge(ctx, args.BranchID, args.Target))
}

func (s *AdeTaskService) BeginMerge(ctx context.Context, args adewire.BeginMergeArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return err
	}
	if err := validateAdeBranchName(args.Target, "target"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.BeginMerge(ctx, args.BranchID, args.Target, args.Push))
}

func (s *AdeTaskService) EndMerge(ctx context.Context, args adewire.BranchArgs) error {
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.EndMerge(args.BranchID))
}

func (s *AdeTaskService) StartRun(ctx context.Context, args adewire.StartRunArgs) (adewire.StartRunResult, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.StartRunResult{}, err
	}
	if len(args.BranchNames) > adeTaskMaxRepoIDs {
		return adewire.StartRunResult{}, adeTaskInvalid("branchNames is too long")
	}
	for id, name := range args.BranchNames {
		if err := validateAdeItemID(id, "branchNames"); err != nil {
			return adewire.StartRunResult{}, err
		}
		if name == "" {
			continue
		}
		if err := validateAdeBranchName(name, "branchNames"); err != nil {
			return adewire.StartRunResult{}, err
		}
	}
	if len(args.Message) > adeMaxMessageBytes {
		return adewire.StartRunResult{}, adeMessageTooLong()
	}
	if err := validateAdeFromStep(args.FromStepID); err != nil {
		return adewire.StartRunResult{}, err
	}
	r, err := s.Engine.StartRun(ctx, args)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) SetTaskWorkflow(ctx context.Context, args adewire.SetTaskWorkflowArgs) (adewire.Task, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.Task{}, err
	}
	if args.WorkflowID != "" && !adeWorkflowIDRe.MatchString(args.WorkflowID) {
		return adewire.Task{}, adeTaskInvalid("workflowId must be 1-64 chars of a-z, 0-9, _ or -")
	}
	t, err := s.Engine.SetTaskWorkflow(ctx, args)
	return t, adeTaskError(err)
}

func (s *AdeTaskService) Approve(ctx context.Context, args adewire.StepArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return err
	}
	if err := validateAdeItemID(args.StepID, "stepId"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.Approve(ctx, args))
}

func (s *AdeTaskService) RetryRun(ctx context.Context, args adewire.RunArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.RunID, "runId"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.RetryRun(ctx, args.RunID))
}

func (s *AdeTaskService) ResumeRun(ctx context.Context, args adewire.RunArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.RunID, "runId"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.ResumeRun(ctx, args.RunID))
}

// ReviewStep describes the branch's review step for its review window.
func (s *AdeTaskService) ReviewStep(ctx context.Context, args adewire.BranchArgs) (adewire.ReviewStepState, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return adewire.ReviewStepState{}, err
	}
	st, err := s.Engine.ReviewStep(ctx, args.BranchID)
	return st, adeTaskError(err)
}

func (s *AdeTaskService) SendReview(ctx context.Context, args adewire.SendReviewArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.RunID, "runId"); err != nil {
		return err
	}
	if args.TargetRunID != "" {
		if err := validateAdeItemID(args.TargetRunID, "targetRunId"); err != nil {
			return err
		}
	}
	if args.Route != "" && args.Route != adewire.ReviewSendImplementer && args.Route != adewire.ReviewSendNew {
		return adeTaskInvalid("route must be implementer or new")
	}
	return adeTaskError(s.Engine.SendReview(ctx, args))
}

func (s *AdeTaskService) FinishReview(ctx context.Context, args adewire.FinishReviewArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.RunID, "runId"); err != nil {
		return err
	}
	if err := validateAdeItemID(args.Result, "result"); err != nil {
		return err
	}
	if utf8.RuneCountInString(args.Note) > adeReviewNoteMax {
		return adeTaskInvalid("note is too long")
	}
	return adeTaskError(s.Engine.FinishReview(ctx, args))
}

func (s *AdeTaskService) StepDone(ctx context.Context, args adewire.StepDoneArgs) (adewire.Task, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.Task{}, err
	}
	if err := validateAdeHandoverNotes(args.Notes); err != nil {
		return adewire.Task{}, err
	}
	t, err := s.Engine.StepDone(ctx, args.TaskID, args.Notes, args.CloseSessions)
	return t, adeTaskError(err)
}

// validateAdeHandoverNotes refuses over-limit text; nil keeps the draft.
func validateAdeHandoverNotes(notes *string) error {
	if notes != nil && len(*notes) > agentmcp.MaxHandoverBytes {
		return ipcerr.T(ipcerr.CodeBadRequest, "backend.space.ade.handoverTooLong.body", nil)
	}
	return nil
}

// Handovers lists a task's handover rows, newest first, archived tasks too.
func (s *AdeTaskService) Handovers(ctx context.Context, args adewire.TaskArgs) (adewire.HandoversResult, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.HandoversResult{}, err
	}
	rows, err := s.Engine.Handovers(ctx, args.TaskID)
	return adewire.HandoversResult{Handovers: rows}, adeTaskError(err)
}

// Timeline returns a task's timeline: the newest events and the step rail derived from them.
func (s *AdeTaskService) Timeline(ctx context.Context, args adewire.TaskArgs) (adewire.TaskTimeline, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.TaskTimeline{}, err
	}
	v, err := s.Engine.Timeline(ctx, args.TaskID)
	return v, adeTaskError(err)
}

// AddNote appends a user note to the task's notes chain.
func (s *AdeTaskService) AddNote(ctx context.Context, args adewire.AddNoteArgs) (adewire.Handover, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.Handover{}, err
	}
	if err := validateAdeNotes(args.Body); err != nil {
		return adewire.Handover{}, err
	}
	h, err := s.Engine.AddNote(ctx, args.TaskID, args.Body)
	return h, adeTaskError(err)
}

// TaskProofs lists a task's proof sessions, newest first, archived tasks too.
func (s *AdeTaskService) TaskProofs(ctx context.Context, args adewire.TaskArgs) (adewire.TaskProofsResult, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.TaskProofsResult{}, err
	}
	rows, err := s.Engine.TaskProofs(ctx, args.TaskID)
	return adewire.TaskProofsResult{Proofs: rows}, adeTaskError(err)
}

// DbAudit lists a task's newest Kira Studio calls and approvals, newest first, archived tasks too.
func (s *AdeTaskService) DbAudit(ctx context.Context, args adewire.DbAuditArgs) (adewire.DbAuditResult, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.DbAuditResult{}, err
	}
	rows, total, err := s.Engine.DbAudit(ctx, args.TaskID, args.Limit)
	return adewire.DbAuditResult{Entries: rows, Total: total}, adeTaskError(err)
}

// UpdateHandover replaces a handover body (note up to 1 MiB, others 16 KiB); empty deletes it.
func (s *AdeTaskService) UpdateHandover(ctx context.Context, args adewire.UpdateHandoverArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.ID, "id"); err != nil {
		return err
	}
	if err := validateAdeNotes(args.Body); err != nil {
		return err
	}
	return adeTaskError(s.Engine.UpdateHandover(ctx, args.ID, args.Body, args.UpdatedAt))
}

// DismissHandover hides the "move to next stage" prompt; the draft stays.
func (s *AdeTaskService) DismissHandover(ctx context.Context, args adewire.TaskArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.DismissHandover(ctx, args.TaskID))
}

// Artifacts lists a task's detected and stored artifacts, archived tasks too; a failed source shows
// as a gap.
func (s *AdeTaskService) Artifacts(ctx context.Context, args adewire.TaskArgs) (adewire.ArtifactsResult, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.ArtifactsResult{}, err
	}
	res, err := s.Engine.TaskArtifacts(ctx, args.TaskID)
	return res, adeTaskError(err)
}

// validateLinkText checks one non-empty, bounded line without control characters.
func validateLinkText(text string) error {
	text = strings.TrimSpace(text)
	if text == "" || len(text) > agentmcp.MaxArtifactURL+agentmcp.MaxArtifactTitle+16 || strings.ContainsFunc(text, unicode.IsControl) {
		return ipcerr.Contract("link text must be one line of at most %d bytes", agentmcp.MaxArtifactURL+agentmcp.MaxArtifactTitle+16)
	}
	return nil
}

func (s *AdeTaskService) AddLink(ctx context.Context, args adewire.AddLinkArgs) (adewire.LinkResult, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.LinkResult{}, err
	}
	if err := validateLinkText(args.Text); err != nil {
		return adewire.LinkResult{}, err
	}
	res, err := s.Engine.AddLink(ctx, args)
	return res, adeTaskError(err)
}

func (s *AdeTaskService) EditLink(ctx context.Context, args adewire.EditLinkArgs) (adewire.LinkResult, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.LinkResult{}, err
	}
	switch args.Slot {
	case "jira", "host":
		if args.ID != "" || args.Kind != "" {
			return adewire.LinkResult{}, ipcerr.Contract("a %s link has neither an id nor a kind", args.Slot)
		}
	case "stored":
		if err := validateAdeItemID(args.ID, "id"); err != nil {
			return adewire.LinkResult{}, err
		}
	default:
		return adewire.LinkResult{}, ipcerr.Contract("slot %q is not jira, host or stored", args.Slot)
	}
	switch {
	case (args.Text == "") == (args.Kind == ""):
		return adewire.LinkResult{}, ipcerr.Contract("give exactly one of text and kind")
	case args.Kind != "" && !agentmcp.ReportableArtifactKind(args.Kind) && args.Kind != "branch":
		return adewire.LinkResult{}, ipcerr.Contract("kind %q is not a link kind", args.Kind)
	case args.Text != "":
		if err := validateLinkText(args.Text); err != nil {
			return adewire.LinkResult{}, err
		}
	}
	res, err := s.Engine.EditLink(ctx, args)
	return res, adeTaskError(err)
}

// RemoveArtifact deletes a stored artifact; detected ones have no id.
func (s *AdeTaskService) RemoveArtifact(ctx context.Context, args adewire.RemoveArtifactArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return err
	}
	if err := validateAdeItemID(args.ID, "id"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.RemoveArtifact(ctx, args))
}

// DismissFoundLink hides a link found in notes and handovers, never main links.
func (s *AdeTaskService) DismissFoundLink(ctx context.Context, args adewire.DismissFoundLinkArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return err
	}
	if err := validateLinkText(args.URL); err != nil {
		return err
	}
	return adeTaskError(s.Engine.DismissFoundLink(ctx, args))
}

func (s *AdeTaskService) SetTaskStep(ctx context.Context, args adewire.SetTaskStepArgs) (adewire.Task, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.Task{}, err
	}
	if err := validateAdeItemID(args.StepID, "stepId"); err != nil {
		return adewire.Task{}, err
	}
	if err := validateAdeFromStep(args.FromStepID); err != nil {
		return adewire.Task{}, err
	}
	if err := validateAdeHandoverNotes(args.Notes); err != nil {
		return adewire.Task{}, err
	}
	t, err := s.Engine.SetTaskStep(ctx, args.TaskID, args.StepID, args.FromStepID, args.Notes, args.CloseSessions)
	return t, adeTaskError(err)
}

// NextPass starts an orchestrator's next pass: first step, with the optional message and previous
// final handover.
func (s *AdeTaskService) NextPass(ctx context.Context, args adewire.NextPassArgs) (adewire.NextPassResult, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.NextPassResult{}, err
	}
	if err := validateAdeFromStep(args.FromStepID); err != nil {
		return adewire.NextPassResult{}, err
	}
	if err := validateAdeHandoverNotes(args.Notes); err != nil {
		return adewire.NextPassResult{}, err
	}
	res, err := s.Engine.NextPass(ctx, args)
	return res, adeTaskError(err)
}

func (s *AdeTaskService) RetrySetup(ctx context.Context, args adewire.BranchArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.RetrySetup(ctx, args.BranchID))
}

func (s *AdeTaskService) ReadLog(ctx context.Context, args adewire.ReadLogArgs) (adewire.LogPage, error) {
	ctx = adeUserCtx(ctx)
	if args.Kind != "run" && args.Kind != "setup" {
		return adewire.LogPage{}, adeTaskInvalid("kind must be run or setup")
	}
	if err := validateAdeItemID(args.ID, "id"); err != nil {
		return adewire.LogPage{}, err
	}
	if args.AfterSeq < 0 {
		return adewire.LogPage{}, adeTaskInvalid("afterSeq must not be negative")
	}
	p, err := s.Engine.ReadLog(ctx, args)
	return p, adeTaskError(err)
}

// RunSandbox returns the sandbox a headless run started with.
func (s *AdeTaskService) RunSandbox(ctx context.Context, args adewire.RunArgs) (adewire.RunSandboxDetail, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.RunID, "runId"); err != nil {
		return adewire.RunSandboxDetail{}, err
	}
	d, err := s.Engine.RunSandbox(ctx, args.RunID)
	return d, adeTaskError(err)
}

// SessionSandbox returns the sandbox a manual step session started with.
func (s *AdeTaskService) SessionSandbox(ctx context.Context, args adewire.SessionSandboxArgs) (adewire.RunSandboxDetail, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.SessionID, "sessionId"); err != nil {
		return adewire.RunSandboxDetail{}, err
	}
	d, err := s.Engine.SessionSandbox(ctx, args.SessionID)
	return d, adeTaskError(err)
}

func (s *AdeTaskService) Sessions(ctx context.Context) (adewire.SessionsResult, error) {
	ctx = adeUserCtx(ctx)
	r, err := s.Engine.Sessions(ctx)
	return r, adeTaskError(err)
}

// MarkSessionSeen clears a finished session's unseen marker; idempotent, true when it was set.
func (s *AdeTaskService) MarkSessionSeen(ctx context.Context, args adewire.MarkSessionSeenArgs) (bool, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.SessionID, "sessionId"); err != nil {
		return false, err
	}
	changed, err := s.Engine.MarkSessionSeen(ctx, args.SessionID)
	return changed, adeTaskError(err)
}

func (s *AdeTaskService) StopRun(ctx context.Context, args adewire.RunArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.RunID, "runId"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.StopRun(ctx, args.RunID))
}

func (s *AdeTaskService) TakeOver(ctx context.Context, args adewire.TakeOverArgs) (adewire.Launch, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.SessionID, "sessionId"); err != nil {
		return adewire.Launch{}, err
	}
	l, err := s.Engine.TakeOver(ctx, args)
	return l, adeTaskError(err)
}

func (s *AdeTaskService) RestartSession(ctx context.Context, args adewire.RestartSessionArgs) (adewire.Launch, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.SessionID, "sessionId"); err != nil {
		return adewire.Launch{}, err
	}
	l, err := s.Engine.RestartSession(ctx, args)
	return l, adeTaskError(err)
}

func (s *AdeTaskService) CloseSession(ctx context.Context, args adewire.CloseSessionArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.SessionID, "sessionId"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.CloseSession(ctx, args))
}

func (s *AdeTaskService) LaunchStep(ctx context.Context, args adewire.LaunchStepArgs) (adewire.Launch, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.Launch{}, err
	}
	if len(args.Message) > adeMaxMessageBytes {
		return adewire.Launch{}, adeMessageTooLong()
	}
	if err := validateAdeFromStep(args.FromStepID); err != nil {
		return adewire.Launch{}, err
	}
	l, err := s.Engine.LaunchStep(ctx, args)
	return l, adeTaskError(err)
}

func (s *AdeTaskService) StartBranch(ctx context.Context, args adewire.StartBranchArgs) (adewire.Launch, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return adewire.Launch{}, err
	}
	if len(args.Message) > adeMaxMessageBytes {
		return adewire.Launch{}, adeMessageTooLong()
	}
	l, err := s.Engine.StartBranch(ctx, args)
	return l, adeTaskError(err)
}

func (s *AdeTaskService) StartAdHoc(ctx context.Context, args adewire.StartAdHocArgs) (adewire.Launch, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return adewire.Launch{}, err
	}
	if args.Provider != "" && !appsettings.ValidProviderID(args.Provider) {
		return adewire.Launch{}, adeTaskInvalid("provider is not a valid agent id")
	}
	l, err := s.Engine.StartAdHoc(ctx, args)
	return l, adeTaskError(err)
}

func (s *AdeTaskService) Send(ctx context.Context, args adewire.SendArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.SessionID, "sessionId"); err != nil {
		return err
	}
	if args.Message == "" {
		return adeTaskInvalid("message is required")
	}
	if len(args.Message) > adeMaxMessageBytes {
		return adeMessageTooLong()
	}
	return adeTaskError(s.Engine.Send(ctx, args))
}

// FocusSession brings a running session's terminal window forward; false, never an error, when it
// stopped or closed.
func (s *AdeTaskService) FocusSession(_ context.Context, args adewire.FocusSessionArgs) (bool, error) {
	if err := validateAdeItemID(args.SessionID, "sessionId"); err != nil {
		return false, err
	}
	if args.TaskID != "" {
		if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
			return false, err
		}
	}
	rec, err := s.Engine.TUISession(args.SessionID)
	if err != nil {
		return false, adeTaskError(err)
	}
	if rec == nil {
		return false, adeTaskError(ade.ErrSessionNotFound)
	}
	if rec.Mode != model.AdeSessionModeTUI || rec.State != model.AdeSessionStateRunning || s.Registry == nil {
		return false, nil
	}
	windowKey, ok := s.Registry.WindowOf(rec.TerminalID)
	if !ok || s.FocusWindow == nil || !s.FocusWindow(windowKey) {
		return false, nil
	}
	taskID := args.TaskID
	if taskID == "" {
		taskID = rec.TaskID
	}
	AdeTaskOpenSession(s.Emit, windowKey, adewire.OpenSessionEvent{TaskID: taskID, BranchID: rec.BranchID, SessionID: rec.ID})
	return true, nil
}

func (s *AdeTaskService) ArchiveRisk(ctx context.Context, args adewire.TaskArgs) (adewire.ArchiveRisk, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.ArchiveRisk{}, err
	}
	r, err := s.Engine.ArchiveRisk(ctx, args.TaskID)
	return r, adeTaskError(err)
}

// RequiredServices reads the repo services a task needs and whether Kira runs each.
func (s *AdeTaskService) RequiredServices(ctx context.Context, args adewire.TaskArgs) (adewire.RequiredServices, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.RequiredServices{}, err
	}
	r, err := s.Engine.RequiredServices(ctx, args.TaskID)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) ArchiveTask(ctx context.Context, args adewire.ArchiveTaskArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.ArchiveTask(ctx, args.TaskID, args.DiscardTokens))
}

// ArchivedTask reads an archived task and its branch rows.
func (s *AdeTaskService) ArchivedTask(_ context.Context, args adewire.TaskArgs) (adewire.ArchivedTask, error) {
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.ArchivedTask{}, err
	}
	r, err := s.Engine.ArchivedTask(args.TaskID)
	return r, adeTaskError(err)
}

// RestoreTask unarchives a task into Later.
func (s *AdeTaskService) RestoreTask(ctx context.Context, args adewire.TaskArgs) (adewire.Task, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.Task{}, err
	}
	t, err := s.Engine.RestoreTask(ctx, args.TaskID)
	return t, adeTaskError(err)
}

// OpenFilesWindow opens or focuses the task's Files window; true = opened.
func (s *AdeTaskService) OpenFilesWindow(ctx context.Context, args adewire.TaskArgs) (bool, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return false, err
	}
	if s.OpenWindow == nil || s.FocusWindow == nil {
		return false, adeTaskInvalid("files windows are not available")
	}
	for {
		res, err := s.Engine.OpenFilesWindow(ctx, args.TaskID)
		if err != nil {
			return false, adeTaskError(err)
		}
		if !res.Existing {
			s.OpenWindow(shell.WindowRecord{Key: res.Key, Order: res.Order})
			if s.SetWindowTitle != nil {
				s.SetWindowTitle(res.Key, res.Title)
			}
			return true, nil
		}
		if s.FocusWindow(res.Key) {
			return false, nil
		}
		// The window closed without its hook: drop the stale entry and reopen.
		s.Engine.ForgetFilesWindow(res.Key)
	}
}

// FilesWindowTarget returns the task a Files window shows, null if windowKey is not one.
func (s *AdeTaskService) FilesWindowTarget(ctx context.Context, args adewire.WindowKeyArgs) (*adewire.TaskFilesWindowTarget, error) {
	if err := validateAdeItemID(args.WindowKey, "windowKey"); err != nil {
		return nil, err
	}
	return s.Engine.FilesWindowTarget(args.WindowKey), nil
}

// OpenReviewWindow opens or focuses the branch's review window; true = opened.
func (s *AdeTaskService) OpenReviewWindow(ctx context.Context, args adewire.BranchArgs) (bool, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return false, err
	}
	if s.OpenWindow == nil || s.FocusWindow == nil {
		return false, adeTaskInvalid("review windows are not available")
	}
	res, err := s.Engine.OpenReviewWindow(ctx, args.BranchID)
	if err != nil {
		return false, adeTaskError(err)
	}
	if res.Existing {
		s.FocusWindow(res.Key)
		return false, nil
	}
	s.OpenWindow(shell.WindowRecord{Key: res.Key, Order: res.Order})
	if s.SetWindowTitle != nil {
		s.SetWindowTitle(res.Key, res.Title)
	}
	return true, nil
}

// ReviewWindowTarget returns what a window reviews, null if it is no review window.
func (s *AdeTaskService) ReviewWindowTarget(ctx context.Context, args adewire.WindowKeyArgs) (*adewire.ReviewWindowTarget, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.WindowKey, "windowKey"); err != nil {
		return nil, err
	}
	t, err := s.Engine.ReviewWindowTarget(ctx, args.WindowKey)
	return t, adeTaskError(err)
}

func (s *AdeTaskService) ReviewWorking(ctx context.Context, args adewire.BranchArgs) (adewire.ReviewWorking, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return adewire.ReviewWorking{}, err
	}
	r, err := s.Engine.ReviewWorking(ctx, args.BranchID)
	return r, adeTaskError(err)
}

func (s *AdeTaskService) ReviewWorkingDiff(ctx context.Context, args adewire.ReviewWorkingDiffArgs) (codeworkspace.DiffContent, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return codeworkspace.DiffContent{}, err
	}
	if args.Path == "" {
		return codeworkspace.DiffContent{}, adeTaskInvalid("path is required")
	}
	d, err := s.Engine.ReviewWorkingDiff(ctx, args.BranchID, args.Path)
	return d, adeTaskError(err)
}

// ReviewAgent returns the task's review agent session and, if running, its terminal window.
func (s *AdeTaskService) ReviewAgent(_ context.Context, args adewire.TaskArgs) (adewire.ReviewAgentState, error) {
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.ReviewAgentState{}, err
	}
	sess, err := s.Engine.ReviewAgent(args.TaskID)
	if err != nil {
		return adewire.ReviewAgentState{}, adeTaskError(err)
	}
	out := adewire.ReviewAgentState{Session: sess}
	if sess != nil && sess.State == model.AdeSessionStateRunning && sess.TerminalID != "" && s.Registry != nil {
		if key, ok := s.Registry.WindowOf(sess.TerminalID); ok {
			out.HostWindowKey = key
		}
	}
	return out, nil
}

// LaunchReviewAgent starts or resumes the review agent; E_CONFLICT if one runs.
func (s *AdeTaskService) LaunchReviewAgent(ctx context.Context, args adewire.TaskArgs) (adewire.ReviewAgentLaunch, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.ReviewAgentLaunch{}, err
	}
	l, err := s.Engine.LaunchReviewAgent(ctx, args.TaskID)
	return l, adeTaskError(err)
}

// ForwardReviewComments pastes open review comments into the task's running review agent.
func (s *AdeTaskService) ForwardReviewComments(ctx context.Context, args adewire.BranchArgs) (adewire.ForwardReviewResult, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return adewire.ForwardReviewResult{}, err
	}
	n, err := s.Engine.ForwardReviewComments(ctx, args.BranchID)
	return adewire.ForwardReviewResult{Count: n}, adeTaskError(err)
}

func (s *AdeTaskService) PanelForward(ctx context.Context, args adewire.TaskArgs) (adewire.PanelForward, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.TaskID, "taskId"); err != nil {
		return adewire.PanelForward{}, err
	}
	out, err := s.Engine.PanelForward(ctx, args.TaskID)
	return out, adeTaskError(err)
}

// ForwardPanelEdits pastes pending panel edits into the step's running agents.
func (s *AdeTaskService) ForwardPanelEdits(ctx context.Context, args adewire.TaskArgs) (adewire.PanelForwardResult, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.TaskID, "taskId"); err != nil {
		return adewire.PanelForwardResult{}, err
	}
	out, err := s.Engine.ForwardPanelEdits(ctx, args.TaskID)
	return out, adeTaskError(err)
}

// DismissPanelEdits drops the pending panel edits without sending them.
func (s *AdeTaskService) DismissPanelEdits(ctx context.Context, args adewire.TaskArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.TaskID, "taskId"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.DismissPanelEdits(ctx, args.TaskID))
}

// ReviewForwardText returns the message ForwardReviewComments would send; it sends nothing.
func (s *AdeTaskService) ReviewForwardText(ctx context.Context, args adewire.BranchArgs) (adewire.ReviewForwardText, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeItemID(args.BranchID, "branchId"); err != nil {
		return adewire.ReviewForwardText{}, err
	}
	text, err := s.Engine.ReviewForwardText(ctx, args.BranchID)
	return adewire.ReviewForwardText{Text: text}, adeTaskError(err)
}

// DetailsDiskChanges lists task folder files that differ from the accepted copy.
func (s *AdeTaskService) DetailsDiskChanges(ctx context.Context, args adewire.DiskChangesArgs) ([]adewire.DiskChange, error) {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return nil, err
	}
	out, err := s.Engine.DiskChanges(ctx, args.TaskID)
	return out, adeTaskError(err)
}

func (s *AdeTaskService) DetailsAcceptDisk(ctx context.Context, args adewire.DiskResolveArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.AcceptDisk(ctx, args.TaskID, args.Paths))
}

func (s *AdeTaskService) DetailsDiscardDisk(ctx context.Context, args adewire.DiskResolveArgs) error {
	ctx = adeUserCtx(ctx)
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return err
	}
	return adeTaskError(s.Engine.DiscardDisk(ctx, args.TaskID, args.Paths))
}

// DetailsFolder is the absolute path of the task's folder.
func (s *AdeTaskService) DetailsFolder(_ context.Context, args adewire.DiskChangesArgs) (adewire.DetailsFolder, error) {
	if err := validateAdeTaskID(args.TaskID, "taskId"); err != nil {
		return adewire.DetailsFolder{}, err
	}
	p, err := s.Engine.TaskFolder(args.TaskID)
	return adewire.DetailsFolder{Path: p}, adeTaskError(err)
}
