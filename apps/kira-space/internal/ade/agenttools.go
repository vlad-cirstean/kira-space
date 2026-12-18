package ade

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"path/filepath"
	"slices"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/ids"
)

const maxBranchNameBytes = 255

func toolErr(err error) error {
	switch {
	case errors.Is(err, ErrInvalidInput):
		return agentmcp.ToolError(strings.TrimPrefix(err.Error(), ErrInvalidInput.Error()+": "))
	case errors.Is(err, repos.ErrTaskNotFound):
		return agentmcp.ToolError("The task no longer exists.")
	}
	return err
}

func (b *TaskBoard) spaceCtx(taskID string) (*taskCtx, error) {
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return nil, toolErr(err)
	}
	if err := b.checkNotArchiving(taskID); err != nil {
		return nil, toolErr(err)
	}
	return tc, nil
}

// spaceWritable lets a review task become a task under agent.reviewTaskWrites, so the call
// proceeds on its own branches; off, a review task refuses writes. The caller holds the task lock.
func (b *TaskBoard) spaceWritable(ctx context.Context, tc *taskCtx) error {
	if tc.task.Kind != model.AdeTaskKindReview {
		return nil
	}
	if !b.rules().ReviewTaskWrites {
		return agentmcp.ToolError("This is a review task. Branches cannot be declared or created on it.")
	}
	kind := model.AdeTaskKindTask
	if _, err := b.UpdateTask(ctx, adewire.UpdateTaskArgs{TaskID: tc.task.ID, Patch: adewire.TaskPatch{Kind: &kind}}); err != nil {
		return toolErr(err)
	}
	if err := b.appendEvent(tc.task.ID, model.AdeEventKindChange, kiraActor, eventData{From: model.AdeTaskKindReview, To: model.AdeTaskKindTask}); err != nil {
		slog.Warn("ade: record review conversion", "scope", "ade", "task", tc.task.ID, "err", err)
	}
	fresh, err := b.loadTaskCtx(tc.task.ID)
	if err != nil {
		return toolErr(err)
	}
	*tc = *fresh
	return nil
}

type repoCandidate struct{ id, name, nickname string }

// resolveRepoRef matches nickname, then name, then code repo id, exactly; a tier with several
// matches is ambiguous, never falling through.
func resolveRepoRef(ref string, cands []repoCandidate, kind string) (string, error) {
	ref = strings.TrimSpace(ref)
	tiers := []func(repoCandidate) string{
		func(c repoCandidate) string { return c.nickname },
		func(c repoCandidate) string { return c.name },
		func(c repoCandidate) string { return c.id },
	}
	if ref != "" {
		for _, key := range tiers {
			var hits []repoCandidate
			for _, c := range cands {
				if key(c) == ref {
					hits = append(hits, c)
				}
			}
			switch len(hits) {
			case 0:
			case 1:
				return hits[0].id, nil
			default:
				matches := make([]string, len(hits))
				for i, h := range hits {
					matches[i] = h.id
				}
				return "", agentmcp.ToolError(fmt.Sprintf("%q matches several repos. Use a code repo id: %s.", ref, strings.Join(matches, ", ")))
			}
		}
	}
	names := make([]string, len(cands))
	for i, c := range cands {
		names[i] = cmpNonEmpty(c.nickname, c.name)
	}
	if kind == "registered" {
		return "", agentmcp.ToolError(fmt.Sprintf("Repo %q is not registered in Kira Space. Registered: %s. Ask the user to import it from Agents > Repositories, then try again.",
			ref, joinOrNone(names)))
	}
	return "", rowMiss{fmt.Sprintf("Repo %q is not on this task. On the task: %s. Name a registered repo; Kira adds it to the task on first use.", ref, joinOrNone(names))}
}

func joinOrNone(s []string) string {
	if len(s) == 0 {
		return "none"
	}
	return strings.Join(s, ", ")
}

func (b *TaskBoard) registeredCandidates() ([]repoCandidate, []model.AdeRepoConfig, error) {
	cfgs, err := b.deps.RepoConfig.List()
	if err != nil {
		return nil, nil, err
	}
	out := make([]repoCandidate, len(cfgs))
	for i, c := range cfgs {
		out[i] = repoCandidate{id: c.CodeRepoID, name: c.Name, nickname: c.Nickname}
	}
	return out, cfgs, nil
}

func (b *TaskBoard) taskCandidates(tc *taskCtx, cfgs []model.AdeRepoConfig) []repoCandidate {
	byID := make(map[string]model.AdeRepoConfig, len(cfgs))
	for _, c := range cfgs {
		byID[c.CodeRepoID] = c
	}
	out := make([]repoCandidate, 0, len(tc.branches))
	seen := make(map[string]bool, len(tc.branches))
	for _, br := range tc.branches {
		if seen[br.CodeRepoID] {
			continue
		}
		seen[br.CodeRepoID] = true
		c := byID[br.CodeRepoID]
		out = append(out, repoCandidate{id: br.CodeRepoID, name: c.Name, nickname: c.Nickname})
	}
	return out
}

func setupInfoFrom(row *model.AdeWorktreeSetup, worktree string) agentmcp.SetupInfo {
	if row == nil {
		if worktree != "" {
			return agentmcp.SetupInfo{State: "ready"}
		}
		return agentmcp.SetupInfo{State: "none"}
	}
	return agentmcp.SetupInfo{State: row.State, Note: row.Note}
}

func (b *TaskBoard) worktreePath(ctx context.Context, sb model.AdeTaskBranch) string {
	path, _ := b.worktreeOf(ctx, sb)
	return path
}

// spaceInfo builds the task as state.yaml and a declare reply show it; registered repos list only
// for a repo-less task or includeRegistered.
func (b *TaskBoard) spaceInfo(ctx context.Context, tc *taskCtx, includeRegistered bool) (agentmcp.TaskInfo, error) {
	return b.spaceInfoWith(ctx, tc, includeRegistered, b.newAttachCache())
}

func (b *TaskBoard) spaceInfoWith(ctx context.Context, tc *taskCtx, includeRegistered bool, cache *attachCache) (agentmcp.TaskInfo, error) {
	_, cfgs, err := b.registeredCandidates()
	if err != nil {
		return agentmcp.TaskInfo{}, err
	}
	setups, err := b.deps.Tasks.SetupByBranch()
	if err != nil {
		return agentmcp.TaskInfo{}, err
	}
	info := agentmcp.TaskInfo{
		Title:      taskTitle(tc.task, tc.branches),
		JiraKey:    tc.task.JiraKey,
		Step:       "",
		Repos:      []agentmcp.TaskRepo{},
		Registered: []agentmcp.RegisteredRepo{},
	}
	info.Step = b.currentStepID(tc)
	for _, br := range tc.branches {
		r := agentmcp.TaskRepo{Repo: tc.nick[br.CodeRepoID], CodeRepoID: br.CodeRepoID}
		if br.Name != "" {
			name := br.Name
			r.Branch = &name
			at, _ := cache.worktree(ctx, br)
			r.Worktree = at.attached
			if at.detached {
				r.Mismatch = &agentmcp.WorktreeMismatch{Folder: at.own, CheckedOut: checkedOutName(at.head)}
			}
		}
		var row *model.AdeWorktreeSetup
		if v, ok := setups[br.ID]; ok {
			row = &v
		}
		r.Setup = setupInfoFrom(row, r.Worktree)
		info.Repos = append(info.Repos, r)
	}
	if includeRegistered || len(tc.branches) == 0 {
		info.Registered = make([]agentmcp.RegisteredRepo, 0, len(cfgs))
		for _, c := range cfgs {
			info.Registered = append(info.Registered, agentmcp.RegisteredRepo{Name: c.Name, Nickname: c.Nickname, CodeRepoID: c.CodeRepoID, Path: c.Root})
		}
	}
	return info, nil
}

// repoAddedNote tells the agent its call put a registered repo on the task.
const repoAddedNote = "note: repo %s is now on this task"

// declareOnUse is the task's repo for ref. A registered repo the task lacks is added as a draft
// row first, with a note saying so; a name that is neither is the task refusal.
func (b *TaskBoard) declareOnUse(ctx context.Context, tc *taskCtx, ref string) (id, note string, err error) {
	reg, cfgs, err := b.registeredCandidates()
	if err != nil {
		return "", "", err
	}
	id, err = resolveRepoRef(ref, b.taskCandidates(tc, cfgs), "task")
	if err == nil {
		return id, "", nil
	}
	rid, rerr := resolveRepoRef(ref, reg, "registered")
	if rerr != nil {
		return "", "", err
	}
	if _, err := b.DeclareRepos(ctx, tc.task.ID, []string{rid}); err != nil {
		return "", "", err
	}
	return rid, fmt.Sprintf(repoAddedNote, strings.TrimSpace(ref)), nil
}

// DeclareRepos adds not-created branches in registered
// repos, ignoring repos the task has.
func (b *TaskBoard) DeclareRepos(ctx context.Context, taskID string, refs []string) (agentmcp.TaskInfo, error) {
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.spaceCtx(taskID)
	if err != nil {
		return agentmcp.TaskInfo{}, err
	}
	if err := b.spaceWritable(ctx, tc); err != nil {
		return agentmcp.TaskInfo{}, err
	}
	cands, _, err := b.registeredCandidates()
	if err != nil {
		return agentmcp.TaskInfo{}, err
	}
	repoIDs := make([]string, 0, len(refs))
	for _, ref := range refs {
		id, err := resolveRepoRef(ref, cands, "registered")
		if err != nil {
			return agentmcp.TaskInfo{}, err
		}
		repoIDs = append(repoIDs, id)
	}
	on := map[string]bool{}
	for _, br := range tc.branches {
		on[br.CodeRepoID] = true
	}
	added := false
	for _, id := range repoIDs {
		if on[id] {
			continue
		}
		on[id] = true
		if _, err := b.deps.Tasks.AddBranch(model.AdeTaskBranch{
			ID: ids.NewID(), TaskID: taskID, CodeRepoID: id, Kind: model.AdeBranchKindMine,
			AddedAt: b.deps.Now().UnixMilli(), Origin: model.AdeBranchOriginAgent, BaseInferred: true,
		}); err != nil {
			return agentmcp.TaskInfo{}, toolErr(err)
		}
		added = true
	}
	if added {
		b.notifyBoard()
	}
	tc, err = b.spaceCtx(taskID)
	if err != nil {
		return agentmcp.TaskInfo{}, err
	}
	return b.spaceInfo(ctx, tc, false)
}

// checkNewBranchName returns the refusal text for a name git rejects or a new branch must never
// take.
func (b *TaskBoard) checkNewBranchName(ctx context.Context, rec model.CodeRepo, name string) (string, error) {
	if refusal, err := b.branchNameRefusal(ctx, rec, name); refusal != "" || err != nil {
		return refusal, err
	}
	return b.reservedBranchText(ctx, rec.ID, name)
}

// branchNameRefusal returns the refusal text for a name git rejects; main and integration branch
// names are valid.
func (b *TaskBoard) branchNameRefusal(ctx context.Context, rec model.CodeRepo, name string) (string, error) {
	switch {
	case name == "" || strings.TrimSpace(name) != name:
		return "The branch name is empty or has leading or trailing spaces.", nil
	case len(name) > maxBranchNameBytes:
		return fmt.Sprintf("The branch name is longer than %d bytes.", maxBranchNameBytes), nil
	case strings.HasPrefix(name, "-") || strings.Contains(name, "@{") || name == "HEAD":
		return fmt.Sprintf("%q is not a valid branch name.", name), nil
	}
	entry, err := b.openRepo(ctx, rec.ID)
	if err != nil {
		return "", fmt.Errorf("ade: check branch name: %w", err)
	}
	valid, err := entry.CheckBranchName(ctx, name)
	if err != nil {
		return "", fmt.Errorf("ade: check branch name: %w", err)
	}
	if !valid {
		return fmt.Sprintf("%q is not a valid git branch name.", name), nil
	}
	return "", nil
}

const (
	reservedMain        = "main"
	reservedIntegration = "integration"
)

// reservedBranch says whether a branch name belongs to the repo itself: its main branch, an
// integration branch, or "" when free.
func (b *TaskBoard) reservedBranch(ctx context.Context, codeRepoID, name string) (string, error) {
	if main := b.mainShortName(ctx, codeRepoID); main != "" && name == main {
		return reservedMain, nil
	}
	cfgs, err := b.deps.RepoConfig.List()
	if err != nil {
		return "", err
	}
	for _, c := range cfgs {
		if c.CodeRepoID == codeRepoID && slices.Contains(c.IntegrationBranches, name) {
			return reservedIntegration, nil
		}
	}
	return "", nil
}

// reservedBranchText is the owner form's refusal text for a name that belongs to the repo, "" when
// free.
func (b *TaskBoard) reservedBranchText(ctx context.Context, codeRepoID, name string) (string, error) {
	kind, err := b.reservedBranch(ctx, codeRepoID, name)
	switch {
	case err != nil:
		return "", err
	case kind == reservedMain:
		return fmt.Sprintf("%q is the repo's main branch. Pick a new feature branch name.", name), nil
	case kind == reservedIntegration:
		return fmt.Sprintf("%q is an integration branch of the repo. Pick a new feature branch name.", name), nil
	}
	return "", nil
}

func checkedOutName(head string) string {
	if head == "" {
		return "HEAD"
	}
	return head
}

// setupDone returns the channel closing when the branch's live setup records its outcome; nil
// (blocks forever) when none runs.
func (b *TaskBoard) setupDone(branchID string) <-chan struct{} {
	b.runMu.Lock()
	defer b.runMu.Unlock()
	if lr := b.setupLive[branchID]; lr != nil {
		return lr.done
	}
	return nil
}

// taskRow resolves an agent's row selector: worktree, else repo and branch; given repo and branch
// must agree with the worktree's row.
func (b *TaskBoard) taskRow(ctx context.Context, tc *taskCtx, cfgs []model.AdeRepoConfig, repo, branch, worktree string) (named *model.AdeTaskBranch, codeRepoID string, err error) {
	if worktree == "" {
		id, err := resolveRepoRef(repo, b.taskCandidates(tc, cfgs), "task")
		if err != nil {
			return nil, "", err
		}
		named, _ := taskRepoRows(tc, id, branch)
		return named, id, nil
	}
	found, shown, err := b.findWorktreeRow(ctx, tc, worktree)
	if err != nil {
		return nil, "", err
	}
	if found < 0 {
		return nil, "", agentmcp.ToolError(fmt.Sprintf("Worktree %q is not a worktree of this task. Its worktrees: %s.", worktree, joinOrNone(nonEmpty(shown))))
	}
	row := &tc.branches[found]
	if err := b.checkWorktreeAgrees(tc, cfgs, row, repo, branch, worktree); err != nil {
		return nil, "", err
	}
	return row, row.CodeRepoID, nil
}

// findWorktreeRow returns the index of the row whose own folder is worktree, else whose attached
// folder is, or -1.
func (b *TaskBoard) findWorktreeRow(ctx context.Context, tc *taskCtx, worktree string) (found int, shown []string, err error) {
	want := filepath.Clean(worktree)
	cache := b.newAttachCache()
	for pass := 0; pass < 2; pass++ {
		for i, row := range tc.branches {
			if row.Name == "" {
				continue
			}
			at, err := cache.worktree(ctx, row)
			if err != nil {
				return -1, nil, err
			}
			if pass == 0 {
				shown = append(shown, cmpNonEmpty(at.attached, at.own))
			}
			cand := at.own
			if pass == 1 {
				cand = at.attached
			}
			if cand != "" && filepath.Clean(cand) == want {
				return i, shown, nil
			}
		}
	}
	return -1, shown, nil
}

func (b *TaskBoard) checkWorktreeAgrees(tc *taskCtx, cfgs []model.AdeRepoConfig, row *model.AdeTaskBranch, repo, branch, worktree string) error {
	if repo != "" {
		id, err := resolveRepoRef(repo, b.taskCandidates(tc, cfgs), "task")
		if err != nil {
			return err
		}
		if id != row.CodeRepoID {
			return agentmcp.ToolError(fmt.Sprintf("Worktree %q belongs to %s, not %s.", worktree, tc.nick[row.CodeRepoID], repo))
		}
	}
	if branch != "" && branch != row.Name {
		return agentmcp.ToolError(fmt.Sprintf("Worktree %q holds branch %s, not %s.", worktree, row.Name, branch))
	}
	return nil
}

func nonEmpty(in []string) []string {
	var out []string
	for _, p := range in {
		if p != "" {
			out = append(out, p)
		}
	}
	return out
}

// ListOperations implements agentmcp.SpaceTools: the task's running git operations that accept a
// cancel.
func (b *TaskBoard) ListOperations(_ context.Context, taskID string) ([]agentmcp.OperationInfo, error) {
	now := time.Now()
	var out []agentmcp.OperationInfo
	for _, r := range b.deps.Ops.CancellableRunning(taskID) {
		if r.Category != oplog.CategoryGit {
			continue
		}
		info := agentmcp.OperationInfo{OpID: r.ID, Kind: r.Kind, Subject: r.Subject, StartedAt: r.StartedAt}
		if t, err := time.Parse(time.RFC3339Nano, r.StartedAt); err == nil {
			info.ElapsedMs = now.Sub(t).Milliseconds()
		}
		out = append(out, info)
	}
	return out, nil
}

// CancelOperation implements agentmcp.SpaceTools; an id outside the task's operations reads as
// unknown.
func (b *TaskBoard) CancelOperation(ctx context.Context, taskID, opID string) (agentmcp.CancelOperationResult, error) {
	ops, _ := b.ListOperations(ctx, taskID)
	for _, op := range ops {
		if op.OpID != opID {
			continue
		}
		if b.deps.Ops.Cancel(opID) {
			return agentmcp.CancelOperationResult{OpID: opID, Kind: op.Kind, Cancelled: true}, nil
		}
		break
	}
	return agentmcp.CancelOperationResult{}, agentmcp.ToolError(fmt.Sprintf("No running operation with id %q; it may have finished. Current ids are in state.yaml operations.", opID))
}
