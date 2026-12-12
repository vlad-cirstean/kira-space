package ade

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"slices"
	"sort"
	"strings"
	"sync"

	"golang.org/x/sync/errgroup"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/packages/theme/src/i18n"
)

// ErrInvalidInput marks a caller mistake; the bridge maps it to E_BAD_REQUEST.
var ErrInvalidInput = errors.New("ade: invalid input")

// ErrStale marks a write built from a board seen before the task moved on; maps to E_CONFLICT.
var ErrStale = errors.New("ade: task moved on")

// ErrPlanChanged marks a SetPlan built on a plan order another write changed; maps to E_CONFLICT.
var ErrPlanChanged = repos.ErrPlanChanged

// ErrWorkingChanged marks a working-review write built from since-changed file content; maps to
// E_CONFLICT.
var ErrWorkingChanged = errors.New("ade: working file changed")

// ErrTaskNoRepo marks a work start on a task with no repo; maps to E_TASK_NO_REPO.
var ErrTaskNoRepo = errors.New("ade: the task has no repo")

func invalid(format string, args ...any) error {
	return fmt.Errorf("%w: %s", ErrInvalidInput, fmt.Sprintf(format, args...))
}

func trimInvalid(err error) string {
	return strings.TrimPrefix(err.Error(), ErrInvalidInput.Error()+": ")
}

func (b *TaskBoard) wireTask(t model.AdeTask) (adewire.Task, error) {
	branches, err := b.deps.Tasks.BranchesLiveOfTask(t.ID)
	if err != nil {
		return adewire.Task{}, err
	}
	var ids []string
	for _, br := range branches {
		ids = append(ids, br.ID)
	}
	runs, err := b.deps.Tasks.RunsOfTask(t.ID)
	if err != nil {
		return adewire.Task{}, err
	}
	reviews, err := b.deps.Tasks.ReviewsOfTask(t.ID)
	if err != nil {
		return adewire.Task{}, err
	}
	out := b.toWireTask(t, ids, runs, reviews)
	b.decorateTask(&out, t, b.liveWorkflows())
	bh, err := b.deps.Tasks.BoardHandoversOf(t.ID)
	if err != nil {
		return adewire.Task{}, err
	}
	b.applyHandovers(&out, bh, branches)
	b.badgeTasks([]adewire.Task{out})
	one := []adewire.Task{out}
	b.applyParents(one)
	b.applyNeedsYou(one)
	return one[0], nil
}

func firstStepID(wf adewire.Workflow) string {
	if i, ok := firstStep(wf); ok {
		return wf.Steps[i].ID
	}
	return ""
}

func (b *TaskBoard) requireRepos(ids []string) error {
	seen := make(map[string]bool, len(ids))
	for _, id := range ids {
		if id == "" || seen[id] {
			return invalid("codeRepoIds must be distinct, non-empty ids")
		}
		seen[id] = true
		rec, err := b.deps.CodeRepos.Get(id)
		if err != nil {
			return err
		}
		if rec == nil {
			return invalid("code repo %s not found", id)
		}
	}
	return nil
}

func (b *TaskBoard) mainShortName(ctx context.Context, codeRepoID string) string {
	entry, err := b.openRepo(ctx, codeRepoID)
	if err != nil {
		return ""
	}
	name, _, ok, err := entry.MainRef(ctx)
	if err != nil || !ok {
		return ""
	}
	short, _ := mainDisplay(name)
	return short
}

func jiraFields(j *adewire.Jira) (key, url string) {
	if j == nil {
		return "", ""
	}
	return j.Key, j.URL
}

// newTaskLink is the task's Jira slot, host URL and title once the link text, if any, is read in.
func (b *TaskBoard) newTaskLink(ctx context.Context, args adewire.CreateTaskArgs) (jiraKey, jiraURL, hostURL, title string, err error) {
	jiraKey, jiraURL = jiraFields(args.Jira)
	title, hostURL = strings.TrimSpace(args.Title), args.HostURL
	if err = checkTaskName(title); err != nil {
		return "", "", "", "", err
	}
	if strings.TrimSpace(args.LinkText) == "" {
		return jiraKey, jiraURL, hostURL, title, nil
	}
	in, ok, err := b.resolveIntake(ctx, args.LinkText)
	if err != nil {
		return "", "", "", "", err
	}
	if !ok {
		return "", "", "", "", linkRefusal(linkErrNotTracker)
	}
	if in.jira != nil && args.Jira == nil {
		jiraKey, jiraURL = in.jira.Key, in.jira.URL
	}
	if in.hostURL != "" {
		if hostURL != "" && !sameLinkURL(hostURL, in.hostURL) {
			return "", "", "", "", invalid("the link and the host URL differ")
		}
		hostURL = in.hostURL
	}
	if title == "" {
		title = in.taskTitle()
	}
	return jiraKey, jiraURL, hostURL, title, nil
}

// checkTaskName refuses a caller-typed title past the limit; a host title is clipped instead.
func checkTaskName(title string) error {
	if len(title) > adewire.MaxTaskNameBytes {
		return invalid("%s", i18n.T("backend.space.ade.nameTooLong.body", nil))
	}
	return nil
}

type newTask struct {
	task      model.AdeTask
	branches  []model.AdeTaskBranch
	entryName string
}

func (b *TaskBoard) buildNewTask(ctx context.Context, args adewire.CreateTaskArgs, kind, parentID string) (newTask, error) {
	jiraKey, jiraURL, hostURL, title, err := b.newTaskLink(ctx, args)
	if err != nil {
		return newTask{}, err
	}
	if title == "" && jiraKey == "" {
		return newTask{}, invalid("a task needs a title or a link")
	}
	if err := b.requireRepos(args.CodeRepoIDs); err != nil {
		return newTask{}, err
	}
	if err := b.checkNewTaskHost(args.HostID, kind); err != nil {
		return newTask{}, err
	}
	var entryName string
	task := model.AdeTask{
		ID: ids.NewID(), Kind: kind, Title: title, JiraKey: jiraKey, JiraURL: jiraURL,
		HostURL: hostURL, CreatedAt: b.deps.Now().UnixMilli(), ParentID: parentID, HostID: args.HostID,
	}
	if args.WorkflowID != "" {
		if b.deps.Workflows == nil {
			return newTask{}, invalid("workflow %q not found", args.WorkflowID)
		}
		wf, ok := b.deps.Workflows.Get(args.WorkflowID)
		if !ok {
			return newTask{}, invalid("workflow %q not found", args.WorkflowID)
		}
		if err := checkWorkflowHost(args.HostID, wf); err != nil {
			return newTask{}, err
		}
		task.WorkflowID, task.EntryStepID = wf.ID, firstStepID(wf)
		for _, st := range wf.Steps {
			if st.ID == task.EntryStepID {
				entryName = cmpNonEmpty(st.Name, st.ID)
			}
		}
	}
	for id := range args.Bases {
		if !slices.Contains(args.CodeRepoIDs, id) {
			return newTask{}, invalid("bases: repo %s is not on the task", id)
		}
	}
	branches := make([]model.AdeTaskBranch, len(args.CodeRepoIDs))
	for i, repoID := range args.CodeRepoIDs {
		base, baseBranchID, err := b.storedBase(ctx, repoID, b.repoNickOf(repoID), args.Bases[repoID])
		if err != nil {
			return newTask{}, err
		}
		branches[i] = model.AdeTaskBranch{
			ID: ids.NewID(), TaskID: task.ID, CodeRepoID: repoID, Kind: model.AdeBranchKindMine,
			Position: i, AddedAt: task.CreatedAt, Base: base, BaseBranchID: baseBranchID,
		}
	}
	return newTask{task: task, branches: branches, entryName: entryName}, nil
}

// CreateTask creates a task with one not-created branch per repo, on `Day` (Later when nil).
func (b *TaskBoard) CreateTask(ctx context.Context, args adewire.CreateTaskArgs) (adewire.Task, error) {
	kind := model.AdeTaskKindTask
	switch args.Kind {
	case "", model.AdeTaskKindTask:
	case model.AdeTaskKindOrchestrator:
		kind = model.AdeTaskKindOrchestrator
	default:
		return adewire.Task{}, invalid("kind %q cannot be created", args.Kind)
	}
	nt, err := b.buildNewTask(ctx, args, kind, "")
	if err != nil {
		return adewire.Task{}, err
	}
	var note *model.AdeHandover
	if strings.TrimSpace(args.Notes) != "" {
		note = &model.AdeHandover{
			ID: ids.NewID(), TaskID: nt.task.ID, FromStepID: nt.task.EntryStepID, FromStepName: nt.entryName, Body: args.Notes, CreatedAt: nt.task.CreatedAt,
		}
	}
	stored, err := b.deps.Tasks.CreateTask(nt.task, nt.branches, args.Day, note)
	if err != nil {
		return adewire.Task{}, err
	}
	b.mirrorTask(stored.ID, userMirror)
	b.notifyBoard()
	return b.wireTask(stored)
}

// UpdateTask applies a patch; a review task becoming a task gets a worktree and prepare script per
// branch.
func (b *TaskBoard) UpdateTask(ctx context.Context, args adewire.UpdateTaskArgs) (adewire.Task, error) {
	p := args.Patch
	if p.Jira != nil && p.ClearJira {
		return adewire.Task{}, invalid("jira and clearJira are mutually exclusive")
	}
	patch := model.AdeTaskPatch{Title: p.Title, HostURL: p.HostURL, Est: p.Est, Color: p.Color, Kind: p.Kind, StatusID: p.StatusID}
	if p.Title != nil {
		trimmed := strings.TrimSpace(*p.Title)
		patch.Title = &trimmed
	}
	switch {
	case p.Jira != nil:
		patch.JiraKey, patch.JiraURL = &p.Jira.Key, &p.Jira.URL
	case p.ClearJira:
		empty := ""
		patch.JiraKey, patch.JiraURL = &empty, &empty
	}
	var converted []model.AdeTaskBranch
	if p.Kind != nil && *p.Kind == model.AdeTaskKindTask {
		var err error
		if converted, err = b.reviewBranchesToMine(args.TaskID); err != nil {
			return adewire.Task{}, err
		}
	}
	var prevTask *model.AdeTask
	if userTrigger(ctx) && (p.Title != nil || p.Jira != nil || p.ClearJira || p.HostURL != nil) {
		if t, err := b.deps.Tasks.GetTask(args.TaskID); err == nil {
			prevTask = &t
		}
	}
	// A status write orders against the automatic status sync, which runs under the task lock.
	task, err := func() (model.AdeTask, error) {
		if patch.StatusID != nil {
			mu := b.taskMu(args.TaskID)
			mu.Lock()
			defer mu.Unlock()
		}
		return b.deps.Tasks.UpdateTask(args.TaskID, patch)
	}()
	b.touchHistory()
	if err != nil {
		return adewire.Task{}, err
	}
	if prevTask != nil {
		b.recordTaskEdit(*prevTask, task)
	}
	b.notifyBoard()
	for _, sb := range converted {
		b.prepareAttached(ctx, sb)
	}
	return b.wireTask(task)
}

// reviewBranchesToMine returns a review task's named review branches as mine, or none when the task
// is not a review.
func (b *TaskBoard) reviewBranchesToMine(taskID string) ([]model.AdeTaskBranch, error) {
	prev, err := b.deps.Tasks.GetTask(taskID)
	if err != nil || prev.Kind != model.AdeTaskKindReview {
		return nil, err
	}
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return nil, err
	}
	var out []model.AdeTaskBranch
	for _, sb := range live {
		if sb.TaskID == taskID && sb.Kind == model.AdeBranchKindReview && sb.Name != "" {
			sb.Kind = model.AdeBranchKindMine
			out = append(out, sb)
		}
	}
	return out, nil
}

func (b *TaskBoard) AddTaskRepo(ctx context.Context, args adewire.AddTaskRepoArgs) (adewire.Branch, error) {
	if err := b.requireRepos([]string{args.CodeRepoID}); err != nil {
		return adewire.Branch{}, err
	}
	var base, baseBranchID string
	if args.Base != nil {
		var err error
		if base, baseBranchID, err = b.storedBase(ctx, args.CodeRepoID, b.repoNickOf(args.CodeRepoID), *args.Base); err != nil {
			return adewire.Branch{}, err
		}
	}
	sb, err := b.deps.Tasks.AddBranch(model.AdeTaskBranch{
		ID: ids.NewID(), TaskID: args.TaskID, CodeRepoID: args.CodeRepoID, Kind: model.AdeBranchKindMine,
		AddedAt: b.deps.Now().UnixMilli(), Base: base, BaseBranchID: baseBranchID,
	})
	if err != nil {
		return adewire.Branch{}, err
	}
	b.notifyBoard()
	return zeroBranch(sb, cmpNonEmpty(sb.Base, b.mainShortName(ctx, sb.CodeRepoID)), nil), nil
}

// CandidateBranches lists local and remote-only branches on no live task, newest commit first;
// empty codeRepoID covers every repo.
func (b *TaskBoard) CandidateBranches(ctx context.Context, codeRepoID string) (adewire.CandidateBranchesResult, error) {
	repoList, err := b.deps.CodeRepos.List()
	if err != nil {
		return adewire.CandidateBranchesResult{}, err
	}
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return adewire.CandidateBranchesResult{}, err
	}
	taken := make(map[string]bool, len(live))
	for _, br := range live {
		taken[br.CodeRepoID+"\x00"+br.Name] = true
	}
	var mu sync.Mutex
	out := make([]adewire.CandidateBranch, 0)
	g, gctx := errgroup.WithContext(ctx)
	g.SetLimit(boardFanOut)
	for _, rec := range repoList {
		if codeRepoID != "" && rec.ID != codeRepoID {
			continue
		}
		g.Go(func() error {
			found, err := b.repoCandidates(gctx, rec.ID, taken)
			if err != nil {
				return nil // an unreadable repo contributes no candidates
			}
			mu.Lock()
			out = append(out, found...)
			mu.Unlock()
			return nil
		})
	}
	_ = g.Wait() // per-repo failures are skipped, never fatal
	sort.SliceStable(out, func(i, j int) bool {
		if out[i].LastCommitAt != out[j].LastCommitAt {
			return out[i].LastCommitAt > out[j].LastCommitAt
		}
		if out[i].CodeRepoID != out[j].CodeRepoID {
			return out[i].CodeRepoID < out[j].CodeRepoID
		}
		return out[i].Name < out[j].Name
	})
	return adewire.CandidateBranchesResult{Branches: out}, nil
}

func (b *TaskBoard) repoCandidates(ctx context.Context, codeRepoID string, taken map[string]bool) ([]adewire.CandidateBranch, error) {
	entry, err := b.openRepo(ctx, codeRepoID)
	if err != nil {
		return nil, err
	}
	rows, err := entry.BranchList(ctx)
	if err != nil {
		return nil, err
	}
	userEmail, err := entry.ConfigValue(ctx, "user.email")
	if err != nil {
		return nil, err
	}
	mainName := ""
	if ref, ok, err := entry.MainRefFromList(ctx, rows); err == nil && ok {
		mainName, _ = mainDisplay(ref)
	}
	seen := map[string]bool{}
	out := make([]adewire.CandidateBranch, 0)
	for _, remoteOnly := range []bool{false, true} {
		for _, r := range rows {
			if (r.Remote != "") != remoteOnly || r.Short == mainName || seen[r.Short] || taken[codeRepoID+"\x00"+r.Short] {
				continue
			}
			seen[r.Short] = true
			out = append(out, adewire.CandidateBranch{
				CodeRepoID: codeRepoID, Name: r.Short, Author: r.AuthorName, LastCommitAt: r.CommitterUnix * 1000,
				RemoteOnly: remoteOnly, Mine: isMine(r.AuthorEmail, userEmail),
				Upstream: r.Upstream, Current: r.IsHead, Subject: r.Subject, Worktree: r.WorktreePath != "",
			})
		}
	}
	return out, nil
}

// AddExistingBranch attaches a git branch to a live task or (taskId "") a new one: review if the
// tip author is not the user.
func (b *TaskBoard) AddExistingBranch(ctx context.Context, args adewire.AddExistingBranchArgs) (adewire.AddExistingBranchResult, error) {
	return joinOp(ctx, b, opKey("attachBranch", args), func(ctx context.Context) (adewire.AddExistingBranchResult, error) {
		return b.addExistingBranch(ctx, args)
	})
}

func (b *TaskBoard) addExistingBranch(ctx context.Context, args adewire.AddExistingBranchArgs) (adewire.AddExistingBranchResult, error) {
	var sb model.AdeTaskBranch
	res, err := b.attachExistingBranch(ctx, args, &sb, newTaskFields{})
	if err != nil {
		return res, err
	}
	if sb.Kind != model.AdeBranchKindReview {
		b.prepareAttached(ctx, sb)
	}
	return res, nil
}

// prepareAttached gives an attached branch its worktree and setup; a failure retries at the next
// Start through the launch gate.
func (b *TaskBoard) prepareAttached(ctx context.Context, sb model.AdeTaskBranch) {
	rec, err := b.deps.CodeRepos.Get(sb.CodeRepoID)
	if err != nil || rec == nil {
		slog.Warn("ade: attached branch worktree", "scope", "ade", "branch", sb.ID, "err", err)
		return
	}
	res, err := b.ensureWorktree(ctx, *rec, sb, newBranchName{})
	if err != nil {
		slog.Warn("ade: attached branch worktree", "scope", "ade", "branch", sb.ID, "err", err)
		b.recordSetupFailure(sb, "could not create the worktree: "+trimInvalid(err))
		return
	}
	if !res.Fresh {
		return
	}
	if err := b.startSetup(*rec, sb, res.Name, res.Path, b.onSetupReady); err != nil {
		slog.Warn("ade: attached branch setup", "scope", "ade", "branch", sb.ID, "err", err)
		b.recordSetupFailure(sb, "could not start the prepare script: "+trimInvalid(err))
	}
	b.notifyBoard()
}

type newTaskFields struct {
	Title, HostURL string
	// ForceReview attaches the branch as review whatever its author email says; fork code is
	// untrusted.
	ForceReview bool
}

type existingBranch struct {
	row  porcelain.InventoryRef
	kind string
}

// resolveExisting finds the branch in the repo inventory and refuses one already on a live task.
// Caller holds the repo mutex.
func (b *TaskBoard) resolveExisting(ctx context.Context, codeRepoID, name, taskKind string, forceReview bool) (existingBranch, error) {
	entry, err := b.openRepo(ctx, codeRepoID)
	if err != nil {
		return existingBranch{}, err
	}
	inv, err := entry.BranchInventory(ctx)
	if err != nil {
		return existingBranch{}, err
	}
	remote, _ := entry.DefaultRemote(ctx)
	row, found := resolveQueuedRef(inv, name, remote)
	if !found {
		return existingBranch{}, invalid("branch %q not found", name)
	}
	userEmail, err := entry.ConfigValue(ctx, "user.email")
	if err != nil {
		return existingBranch{}, err
	}
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return existingBranch{}, err
	}
	for _, br := range live {
		if br.CodeRepoID == codeRepoID && br.Name == name {
			return existingBranch{}, repos.ErrBranchOnTask
		}
	}
	kind := resolveKind(row, userEmail, "")
	if forceReview {
		kind = model.AdeBranchKindReview
	}
	if taskKind == model.AdeTaskKindParked {
		kind = model.AdeBranchKindParked
	}
	return existingBranch{row: row, kind: kind}, nil
}

func (b *TaskBoard) draftOf(taskID, codeRepoID string) (*model.AdeTaskBranch, error) {
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return nil, err
	}
	for _, br := range live {
		if br.TaskID == taskID && br.CodeRepoID == codeRepoID && br.Name == "" {
			return &br, nil
		}
	}
	return nil, nil
}

func (b *TaskBoard) attachExistingBranch(ctx context.Context, args adewire.AddExistingBranchArgs, attached *model.AdeTaskBranch, nf newTaskFields) (adewire.AddExistingBranchResult, error) {
	if err := b.requireRepos([]string{args.CodeRepoID}); err != nil {
		return adewire.AddExistingBranchResult{}, err
	}
	if args.TaskID != "" {
		// Task lock before repo lock, the order every task write takes.
		tmu := b.taskMu(args.TaskID)
		tmu.Lock()
		defer tmu.Unlock()
	}
	mu := b.repoMutex(args.CodeRepoID)
	mu.Lock()
	defer mu.Unlock()

	var task model.AdeTask
	var err error
	if args.TaskID != "" {
		if task, err = b.deps.Tasks.GetTask(args.TaskID); err != nil {
			return adewire.AddExistingBranchResult{}, err
		}
	}
	target, err := b.resolveExisting(ctx, args.CodeRepoID, args.Name, task.Kind, nf.ForceReview)
	if err != nil {
		return adewire.AddExistingBranchResult{}, err
	}

	now := b.deps.Now().UnixMilli()
	var sb model.AdeTaskBranch
	if args.TaskID == "" {
		task = model.AdeTask{ID: ids.NewID(), Kind: model.AdeTaskKindTask, CreatedAt: now, Title: nf.Title, HostURL: nf.HostURL}
		if target.kind == model.AdeBranchKindReview {
			task.Kind, task.Owner = model.AdeTaskKindReview, target.row.AuthorName
		}
		sb = model.AdeTaskBranch{ID: ids.NewID(), TaskID: task.ID, CodeRepoID: args.CodeRepoID, Name: args.Name, Kind: target.kind, AddedAt: now}
		if task, err = b.deps.Tasks.CreateTask(task, []model.AdeTaskBranch{sb}, nil, nil); err != nil {
			return adewire.AddExistingBranchResult{}, err
		}
		b.mirrorTask(task.ID, userMirror)
	} else {
		sb = model.AdeTaskBranch{ID: ids.NewID(), TaskID: task.ID, CodeRepoID: args.CodeRepoID, Name: args.Name, Kind: target.kind, AddedAt: now}
		draft, err := b.draftOf(task.ID, args.CodeRepoID)
		if err != nil {
			return adewire.AddExistingBranchResult{}, err
		}
		if draft != nil {
			if _, _, err := b.editableRow(ctx, draft.TaskID, draft.ID); err != nil {
				return adewire.AddExistingBranchResult{}, err
			}
			err = b.deps.Tasks.DetachBranch(draft.ID, &sb, now)
		} else {
			sb, err = b.deps.Tasks.AddBranch(sb)
		}
		if err != nil {
			return adewire.AddExistingBranchResult{}, err
		}
	}
	*attached = sb
	b.notifyBoard()
	facts := b.repoFacts(ctx, args.CodeRepoID, []model.AdeTaskBranch{sb}, nil)
	b.applyChecks(args.CodeRepoID, facts)
	wt, err := b.wireTask(task)
	if err != nil {
		return adewire.AddExistingBranchResult{}, err
	}
	return adewire.AddExistingBranchResult{Task: wt, Branch: facts.branches[sb.ID]}, nil
}

func (b *TaskBoard) SetPlan(_ context.Context, args adewire.SetPlanArgs) error {
	tasks, err := b.deps.Tasks.ListLive()
	if err != nil {
		return err
	}
	live := make(map[string]bool, len(tasks))
	for _, t := range tasks {
		live[t.ID] = true
	}
	seen := make(map[string]bool, len(args.Order))
	for _, id := range args.Order {
		if !live[id] || seen[id] {
			return invalid("order names %q, which is not a live task listed once", id)
		}
		seen[id] = true
	}
	for id := range args.Days {
		if !live[id] {
			return invalid("days names %q, which is not a live task", id)
		}
	}
	if err := b.deps.Tasks.SetPlan(args.Rev, args.Order, args.Days); err != nil {
		return err
	}
	b.notifyBoard()
	return nil
}

// ShelveTask moves a task onto the Later or Backlog shelf, dropping its day.
func (b *TaskBoard) ShelveTask(_ context.Context, args adewire.ShelveTaskArgs) error {
	if args.Shelf != adewire.ShelfLater && args.Shelf != adewire.ShelfBacklog {
		return invalid("shelf must be %q or %q", adewire.ShelfLater, adewire.ShelfBacklog)
	}
	if args.BeforeID == args.TaskID {
		return invalid("a task cannot go before itself")
	}
	mu := b.taskMu(args.TaskID)
	mu.Lock()
	defer mu.Unlock()
	t, err := b.deps.Tasks.GetTask(args.TaskID)
	if err != nil {
		return err
	}
	if t.ArchivedAt != nil {
		return repos.ErrTaskNotFound
	}
	if t.Kind == model.AdeTaskKindReview {
		return invalid("a review item stays on the Plan")
	}
	if err := b.deps.Tasks.Shelve(args.TaskID, args.Shelf == adewire.ShelfBacklog, args.BeforeID); err != nil {
		if errors.Is(err, repos.ErrShelfTarget) {
			return invalid("beforeId is not on the %s shelf", args.Shelf)
		}
		return err
	}
	b.notifyBoard()
	return nil
}

// CaptureTask adds a task at the top of Later or of Day. Text that is one tracker link, in Title or
// Link, creates the task linked and, without another title, titled from the link.
func (b *TaskBoard) CaptureTask(ctx context.Context, args adewire.CaptureTaskArgs) (adewire.Task, error) {
	title, link := strings.TrimSpace(args.Title), strings.TrimSpace(args.Link)
	if link == "" && title != "" {
		if c, ok := b.ClassifyIntake(ctx, title); ok {
			link, title = title, clipBytes(c.Title, adewire.MaxTaskNameBytes)
		}
	}
	task := model.AdeTask{ID: ids.NewID(), Kind: model.AdeTaskKindTask, CreatedAt: b.deps.Now().UnixMilli()}
	if link != "" {
		in, ok, err := b.resolveIntake(ctx, link)
		if err != nil {
			return adewire.Task{}, err
		}
		if !ok {
			return adewire.Task{}, linkRefusal(linkErrNotTracker)
		}
		if title == "" || title == link {
			title = in.taskTitle()
		}
		if in.jira != nil {
			task.JiraKey, task.JiraURL = in.jira.Key, in.jira.URL
		}
		task.HostURL = in.hostURL
	}
	if title == "" {
		return adewire.Task{}, invalid("title is required")
	}
	if err := checkTaskName(title); err != nil {
		return adewire.Task{}, err
	}
	task.Title = title
	stored, err := b.deps.Tasks.CaptureTask(task, args.Day)
	if err != nil {
		return adewire.Task{}, err
	}
	if link != "" {
		b.mirrorTask(stored.ID, userMirror)
	}
	b.notifyBoard()
	return b.wireTask(stored)
}

// parentRef names a row a branch would sit on: by id, else by branch name in its repo.
type parentRef struct{ id, repoID, name string }

// writeLinks runs write under queueMu once the live rows read now show no cycle through the given
// parent edges of selfID: a plan's earlier check can predate another window's base or queue write,
// and only one such write passes check and store at a time. Callers hold their task mutex.
func (b *TaskBoard) writeLinks(selfID string, parents []parentRef, write func() error) error {
	b.queueMu.Lock()
	defer b.queueMu.Unlock()
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return err
	}
	byID := make(map[string]model.AdeTaskBranch, len(live))
	for _, br := range live {
		byID[br.ID] = br
	}
	for _, br := range live {
		for _, p := range parents {
			named := p.name != "" && br.CodeRepoID == p.repoID && br.Name == p.name
			if (br.ID == p.id && p.id != "" || named) && br.ID != selfID && queueCycle(byID, selfID, br) {
				return invalid("that base or queue link would form a cycle (%s is stacked on this branch)", cmpNonEmpty(br.Name, "an unnamed branch"))
			}
		}
	}
	return write()
}

func (b *TaskBoard) SetQueuedAfter(_ context.Context, args adewire.SetQueuedAfterArgs) error {
	// Read, cycle check and write run as one step: two opposite links never both pass.
	b.queueMu.Lock()
	defer b.queueMu.Unlock()
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return err
	}
	byID := make(map[string]model.AdeTaskBranch, len(live))
	for _, br := range live {
		byID[br.ID] = br
	}
	self, ok := byID[args.BranchID]
	if !ok {
		return repos.ErrBranchMissing
	}
	if args.AfterBranchID != "" {
		after, ok := byID[args.AfterBranchID]
		switch {
		case !ok:
			return invalid("afterBranchId %q is not a live branch", args.AfterBranchID)
		case after.ID == self.ID:
			return invalid("a branch cannot be queued after itself")
		case after.CodeRepoID != self.CodeRepoID:
			return invalid("a branch can only be queued after a branch of the same repo")
		}
		if queueCycle(byID, self.ID, after) {
			return invalid("queuing after that branch would form a cycle")
		}
	}
	if err := b.deps.Tasks.SetQueuedAfter(args.BranchID, args.AfterBranchID); err != nil {
		return err
	}
	b.notifyBoard()
	return nil
}

func (b *TaskBoard) Workflows(_ context.Context) (adewire.WorkflowsResult, error) {
	usedBy, err := b.workflowUsage()
	if err != nil {
		return adewire.WorkflowsResult{}, err
	}
	res := b.deps.Workflows.List(usedBy)
	res.Steps = b.stepList()
	if b.deps.Workflows.Steps != nil {
		res.StepsDir = b.deps.Workflows.Steps.Dir
	}
	res.Sandbox = b.sandboxSupport()
	res.StageSettings = stageCatalog()
	return res, nil
}

func (b *TaskBoard) Repos(_ context.Context) (adewire.ReposResult, error) {
	configs, err := b.deps.RepoConfig.List()
	if err != nil {
		return adewire.ReposResult{}, err
	}
	folders, err := b.deps.RepoConfig.Folders()
	if err != nil {
		return adewire.ReposResult{}, err
	}
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return adewire.ReposResult{}, err
	}
	used := make(map[string]bool)
	for _, br := range live {
		used[br.CodeRepoID] = true
	}
	out := adewire.ReposResult{Repos: make([]adewire.Repo, 0, len(configs)), Folders: make([]adewire.Folder, 0, len(folders))}
	for _, c := range configs {
		prepare, timeout, basePath := "", model.DefaultPrepareTimeout, ""
		if b.deps.GitRepoSettings != nil {
			if s, err := b.deps.GitRepoSettings(c.RepoID); err == nil {
				prepare, timeout, basePath = s.WorktreePrepareScript, s.WorktreePrepareTimeout, s.WorktreeBasePath
			}
		}
		stem, problem := "", (*adewire.RepoProblem)(nil)
		if b.deps.RepoFile != nil {
			stem, problem = b.deps.RepoFile(c.RepoID)
		}
		r := adewire.Repo{
			File: stem, Problem: problem,
			CodeRepoID: c.CodeRepoID, Name: c.Name, Nickname: c.Nickname, Path: c.Root, Source: c.Source,
			UsedByTasks: used[c.CodeRepoID], IntegrationBranches: nonNil(c.IntegrationBranches),
			PrepareScript: prepare, PrepareTimeout: timeout, WorktreeBasePath: basePath, Environments: make([]adewire.Environment, len(c.Environments)),
		}
		for i, e := range c.Environments {
			r.Environments[i] = adewire.Environment{Name: e.Name, DeployedShaScript: e.DeployedShaScript}
		}
		out.Repos = append(out.Repos, r)
	}
	for _, f := range folders {
		out.Folders = append(out.Folders, wireFolder(f))
	}
	return out, nil
}

// queueCycle reports whether any parent chain from start reaches selfID. Every parent edge counts
// (base branch, queue link, base name), so the answer holds under any precedence between them.
func queueCycle(byID map[string]model.AdeTaskBranch, selfID string, start model.AdeTaskBranch) bool {
	byName := make(map[[2]string]string, len(byID))
	for _, br := range byID {
		key := [2]string{br.CodeRepoID, br.Name}
		if br.Name == "" || (br.Adopted && byName[key] != "") {
			continue
		}
		byName[key] = br.ID // an owner row beats adopted rows
	}
	seen := map[string]bool{}
	stack := []model.AdeTaskBranch{start}
	for len(stack) > 0 {
		cur := stack[len(stack)-1]
		stack = stack[:len(stack)-1]
		if seen[cur.ID] {
			continue
		}
		seen[cur.ID] = true
		parents := []string{cur.BaseBranchID, cur.QueuedAfter}
		if cur.Base != "" {
			parents = append(parents, byName[[2]string{cur.CodeRepoID, cur.Base}])
		}
		for _, parent := range parents {
			if parent == "" || parent == cur.ID {
				continue
			}
			if parent == selfID {
				return true
			}
			if next, ok := byID[parent]; ok {
				stack = append(stack, next)
			}
		}
	}
	return false
}

func (b *TaskBoard) hostRegistry() *githost.Registry {
	if b.deps.Registry == nil {
		return nil
	}
	return b.deps.Registry.Hosts.Registry
}

func (b *TaskBoard) hostLink(raw string) *githost.Link {
	if raw == "" || b.deps.Registry == nil {
		return nil
	}
	l, ok := b.deps.Registry.Hosts.Registry.ParseLink(raw)
	if !ok {
		return nil
	}
	return &l
}
