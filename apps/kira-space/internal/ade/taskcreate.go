package ade

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/approvals"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/prompts"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// An orchestrator asks the user to approve a child task; each create_task call blocks, lock-free,
// until answered, timed out or abandoned.

type taskVerdict int

const (
	taskApproved taskVerdict = iota
	taskDenied
	taskTimedOut
	taskAbandoned
)

type taskRequest struct {
	ref      string
	parentID string
	item     approvals.Item
	result   chan taskVerdict // buffered 1: the one resolver never blocks
}

// taskRequests holds open requests; items open and close under mu so a fast answer cannot precede
// opening.
type taskRequests struct {
	mu   sync.Mutex
	byID map[string]*taskRequest
}

type taskCreateRepo struct {
	CodeRepoID string `json:"codeRepoId"`
	Name       string `json:"name"`
	Base       string `json:"base"`
}

type taskCreatePayload struct {
	ParentTaskID string           `json:"parentTaskId"`
	ParentTitle  string           `json:"parentTitle"`
	Title        string           `json:"title"`
	Workflow     string           `json:"workflow,omitempty"`
	Repos        []taskCreateRepo `json:"repos"`
	Brief        string           `json:"brief"`
}

type childPlan struct {
	parentTitle string
	title       string
	workflow    string
	repos       []taskCreateRepo
	bases       map[string]adewire.BaseChoice
	brief       string
	source      string
	step        string
}

func taskCreateItemID(ref string) string { return approvals.KindTaskCreate + ":" + ref }

// taskCreateOwner answers task.create approvals items.
type taskCreateOwner struct{ b *TaskBoard }

// Answer approves or denies; the item has no options.
func (o taskCreateOwner) Answer(ref string, a approvals.Answer) error {
	v := taskDenied
	if a.Approve {
		v = taskApproved
	}
	if !o.b.resolveTaskRequest(ref, v) {
		return ipcerr.NotFoundNamed("approval")
	}
	return nil
}

func (b *TaskBoard) taskRequestWait() time.Duration {
	if b.deps.TaskRequestWait > 0 {
		return b.deps.TaskRequestWait
	}
	return prompts.AnswerWait
}

// resolveTaskRequest withdraws the item and hands the call the verdict; first resolver wins, false
// if already resolved.
func (b *TaskBoard) resolveTaskRequest(ref string, v taskVerdict) bool {
	q := &b.taskReqs
	q.mu.Lock()
	defer q.mu.Unlock()
	r := q.byID[ref]
	if r == nil {
		return false
	}
	delete(q.byID, ref)
	if b.deps.Approvals != nil {
		b.deps.Approvals.Remove(taskCreateItemID(ref))
	}
	r.result <- v
	return true
}

func (b *TaskBoard) abandonTaskRequests(taskID string) {
	q := &b.taskReqs
	q.mu.Lock()
	var refs []string
	for ref, r := range q.byID {
		if r.parentID == taskID {
			refs = append(refs, ref)
		}
	}
	q.mu.Unlock()
	for _, ref := range refs {
		b.resolveTaskRequest(ref, taskAbandoned)
	}
}

func (b *TaskBoard) abandonAllTaskRequests() {
	q := &b.taskReqs
	q.mu.Lock()
	refs := make([]string, 0, len(q.byID))
	for ref := range q.byID {
		refs = append(refs, ref)
	}
	q.mu.Unlock()
	for _, ref := range refs {
		b.resolveTaskRequest(ref, taskAbandoned)
	}
}

// maxOpenTaskRequests caps the create_task approvals one orchestrator holds open at once, so a
// looping or parallel agent cannot flood the queue. Only agent.confirmTaskCreate opens approvals.
const maxOpenTaskRequests = 3

func (b *TaskBoard) openTaskRequest(parentID string, p childPlan, expires time.Time) (*taskRequest, error) {
	ref := ids.NewID()
	pl := taskCreatePayload{
		ParentTaskID: parentID, ParentTitle: p.parentTitle, Title: p.title,
		Workflow: p.workflow, Repos: p.repos, Brief: p.brief,
	}
	if pl.Repos == nil {
		pl.Repos = []taskCreateRepo{}
	}
	raw, err := json.Marshal(pl)
	if err != nil {
		// Plain strings and slices only; a failure is a programming error.
		panic("ade: task request payload: " + err.Error())
	}
	r := &taskRequest{ref: ref, parentID: parentID, result: make(chan taskVerdict, 1)}
	r.item = approvals.Item{
		ID: taskCreateItemID(ref), Kind: approvals.KindTaskCreate, CreatedAt: b.deps.Now().UnixMilli(), ExpiresAt: expires.UnixMilli(),
		Origin:    approvals.Origin{Task: p.parentTitle, Step: p.step, Source: p.source},
		Target:    approvals.Target{Name: p.title, Kind: "task"},
		Operation: approvals.Operation{Class: "create", Tone: "caution"},
		Reason:    "request", Payload: raw,
		Title: i18n.T("backend.prompt.taskCreate.title", map[string]string{"task": p.parentTitle}),
	}
	q := &b.taskReqs
	q.mu.Lock()
	defer q.mu.Unlock()
	if q.byID == nil {
		q.byID = map[string]*taskRequest{}
	}
	open := 0
	for _, o := range q.byID {
		if o.parentID == parentID {
			open++
		}
	}
	if open >= maxOpenTaskRequests {
		return nil, agentmcp.ToolError(fmt.Sprintf("%d create_task requests are already waiting for the user's answer. Wait for pending task requests to be answered before asking for more.", open))
	}
	q.byID[ref] = r
	if b.deps.Approvals != nil {
		b.deps.Approvals.Put(r.item)
	}
	return r, nil
}

// SpawnTask implements agentmcp.OrchestratorTools; bad input fails before any prompt, and the call
// waits without the task lock.
func (b *TaskBoard) SpawnTask(ctx context.Context, call agentmcp.SpaceCall, args agentmcp.CreateTaskArgs) (agentmcp.CreateTaskResult, error) {
	plan, err := b.planChildTask(ctx, call, args)
	if err != nil {
		return agentmcp.CreateTaskResult{}, err
	}
	if !b.rules().ConfirmTaskCreate {
		res, err := b.createChild(call, plan, agentmcp.CreateTaskResult{Title: plan.title})
		if err == nil && res.Outcome == agentmcp.TaskCreated {
			b.recordAutoCreate(call.TaskID, res.TaskID, plan.title)
		}
		return res, err
	}
	wait := b.taskRequestWait()
	req, err := b.openTaskRequest(call.TaskID, plan, b.deps.Now().Add(wait))
	if err != nil {
		return agentmcp.CreateTaskResult{}, err
	}
	op := b.startAgentOp(ctx, opAgentApproval, call.TaskID, plan.title)
	b.notifyBoard()

	timer := time.NewTimer(wait)
	defer timer.Stop()
	var verdict taskVerdict
	select {
	case verdict = <-req.result:
	case <-timer.C:
		verdict = b.finishWait(req, taskTimedOut)
	case <-ctx.Done():
		verdict = b.finishWait(req, taskAbandoned)
	}
	finishApprovalOp(op, verdict)
	res := agentmcp.CreateTaskResult{Title: plan.title}
	switch verdict {
	case taskApproved:
		return b.createChild(call, plan, res)
	case taskDenied:
		res.Outcome, res.Next = agentmcp.TaskDenied, "The user denied this task. Do not retry it unchanged: continue without it or change the request."
	case taskTimedOut:
		res.Outcome, res.Next = agentmcp.TaskTimeout, fmt.Sprintf("The user did not answer within %s. Call create_task again if the work is still needed.", waitText(wait))
	default:
		res.Outcome, res.Next = agentmcp.TaskFailed, "The request was withdrawn before the user answered."
	}
	return res, nil
}

// recordAutoCreate marks a sub-task created without approval on the parent's timeline; the UI
// offers Undo while the child lives.
func (b *TaskBoard) recordAutoCreate(parentID, childID, title string) {
	mu := b.taskMu(parentID)
	mu.Lock()
	defer mu.Unlock()
	if err := b.appendEvent(parentID, model.AdeEventAutoAccept, kiraActor, eventData{Cause: adewire.CauseTaskCreate, ChildID: childID, Title: title}); err != nil {
		slog.Warn("ade: record auto-created task", "scope", "ade", "task", parentID, "err", err)
	}
}

// finishWait withdraws a call whose wait ended; the verdict is the raced-in answer, if any.
func (b *TaskBoard) finishWait(r *taskRequest, v taskVerdict) taskVerdict {
	b.resolveTaskRequest(r.ref, v)
	return <-r.result
}

func (b *TaskBoard) planChildTask(ctx context.Context, call agentmcp.SpaceCall, args agentmcp.CreateTaskArgs) (childPlan, error) {
	mu := b.taskMu(call.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.spaceCtx(call.TaskID)
	if err != nil {
		return childPlan{}, err
	}
	if tc.task.ParentID != "" {
		return childPlan{}, agentmcp.ToolError("A child task cannot create tasks.")
	}
	p := childPlan{
		parentTitle: taskTitle(tc.task, tc.branches), title: args.Title, workflow: args.Workflow, brief: args.Brief,
		bases: map[string]adewire.BaseChoice{},
	}
	p.source, p.step = b.callSource(tc, call)
	cands, _, err := b.registeredCandidates()
	if err != nil {
		return childPlan{}, err
	}
	seen := map[string]bool{}
	for _, r := range args.Repos {
		id, err := resolveRepoRef(r.Repo, cands, "registered")
		if err != nil {
			return childPlan{}, err
		}
		if seen[id] {
			return childPlan{}, agentmcp.ToolError(fmt.Sprintf("Repo %s is listed twice.", r.Repo))
		}
		seen[id] = true
		nick := b.repoNickOf(id)
		if r.Base != "" {
			if _, _, err := b.storedBase(ctx, id, nick, adewire.BaseChoice{Ref: r.Base}); err != nil {
				return childPlan{}, toolErr(err)
			}
			p.bases[id] = adewire.BaseChoice{Ref: r.Base}
		}
		p.repos = append(p.repos, taskCreateRepo{CodeRepoID: id, Name: nick, Base: r.Base})
	}
	return p, nil
}

// createChild creates the approved child, re-checked under the parent's lock; it inherits the
// parent's plan day, today if off plan.
func (b *TaskBoard) createChild(call agentmcp.SpaceCall, p childPlan, res agentmcp.CreateTaskResult) (agentmcp.CreateTaskResult, error) {
	fail := func(text string) (agentmcp.CreateTaskResult, error) {
		res.Outcome, res.Next = agentmcp.TaskFailed, text
		return res, nil
	}
	mu := b.taskMu(call.TaskID)
	mu.Lock()
	defer mu.Unlock()
	ctx := b.ctx
	tc, err := b.loadTaskCtx(call.TaskID)
	if err != nil || !model.IsWorkKind(tc.task.Kind) || tc.task.ParentID != "" {
		return fail("The parent task is archived or cannot take child tasks, so the task was not created.")
	}
	rows, err := b.deps.Tasks.PlanRows()
	if err != nil {
		return agentmcp.CreateTaskResult{}, err
	}
	var day *string
	backlog := false
	today := b.deps.Now().Format("2006-01-02")
	day = &today
	for _, row := range rows {
		if row.TaskID == call.TaskID {
			day, backlog = row.Day, row.Backlog
		}
	}
	args := adewire.CreateTaskArgs{Title: p.title, Bases: p.bases}
	for _, r := range p.repos {
		args.CodeRepoIDs = append(args.CodeRepoIDs, r.CodeRepoID)
	}
	nt, err := b.buildNewTask(ctx, args, model.AdeTaskKindTask, call.TaskID)
	if err != nil {
		if errors.Is(err, ErrInvalidInput) {
			return fail(trimInvalid(err))
		}
		return agentmcp.CreateTaskResult{}, err
	}
	brief := model.AdeHandover{
		ID: ids.NewID(), TaskID: nt.task.ID, FromStepName: p.parentTitle, FromTaskID: call.TaskID, Body: p.brief, CreatedAt: nt.task.CreatedAt,
	}
	child, err := b.deps.Tasks.CreateChildTask(nt.task, nt.branches, day, brief)
	if err != nil {
		return agentmcp.CreateTaskResult{}, err
	}
	if backlog {
		if err := b.deps.Tasks.Shelve(child.ID, true, ""); err != nil {
			slog.Warn("ade: shelve child task", "scope", "ade", "task", child.ID, "err", err)
		}
	}
	if p.workflow != "" {
		if err := b.appendEvent(child.ID, adewire.EventWorkflowPick, b.actorOf(call), eventData{Workflow: p.workflow, Reason: "from parent"}); err != nil {
			slog.Warn("ade: record child workflow", "scope", "ade", "task", child.ID, "err", err)
		}
	}
	b.mirrorTask(child.ID, userMirror)
	b.notifyBoard()
	res.Outcome, res.TaskID = agentmcp.TaskCreated, child.ID
	res.Next = "Task created. The user starts it and you are not woken when it finishes, so do not wait: carry on or finish your step. In a later pass, read its handovers in ../" + pathSegment(child.ID) + "/handovers/ (state.yaml chain lists it)."
	return res, nil
}

// compile-time check: the board serves the orchestrator tools.
var _ agentmcp.OrchestratorTools = (*TaskBoard)(nil)

// waitText is d in whole minutes, or seconds under one.
func waitText(d time.Duration) string {
	if d >= time.Minute {
		return fmt.Sprintf("%d minutes", int(d/time.Minute))
	}
	return fmt.Sprintf("%d seconds", int(d/time.Second))
}
