package ade

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"path/filepath"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

const (
	sourceRun        = "run"
	sourceSession    = "session"
	sourceAutomation = "automation"
)

const (
	holderNone    = "none"
	holderOwn     = "own"     // the asking row's own worktree
	holderTask    = "task"    // another live row's own worktree
	holderMain    = "main"    // the repo's main checkout
	holderOther   = "other"   // any other registered worktree
	holderMissing = "missing" // registered, but the folder is gone
)

type holderInfo struct {
	class string
	path  string
	row   *model.AdeTaskBranch // the live row behind holderTask
}

func (b *TaskBoard) classifyHolder(rec model.CodeRepo, root string, live []model.AdeTaskBranch, self *model.AdeTaskBranch, path string) holderInfo {
	if path == "" {
		return holderInfo{class: holderNone}
	}
	clean := filepath.Clean(path)
	if self != nil {
		if own := b.ownWorktreePath(rec.Name, *self); own != "" && clean == filepath.Clean(own) {
			return holderInfo{class: holderOwn, path: path}
		}
	}
	if row, ok := b.worktreeOwners(rec.Name, live, rec.ID)[clean]; ok && (self == nil || row.ID != self.ID) {
		return holderInfo{class: holderTask, path: path, row: &row}
	}
	if clean == filepath.Clean(root) {
		return holderInfo{class: holderMain, path: path}
	}
	if _, err := fileservice.Host().Lstat(path); err != nil {
		return holderInfo{class: holderMissing, path: path}
	}
	return holderInfo{class: holderOther, path: path}
}

func (b *TaskBoard) taskTitleOf(taskID string) string {
	t, err := b.deps.Tasks.GetTask(taskID)
	if err != nil {
		return ""
	}
	return taskTitle(t, nil)
}

// donorBusy says why Kira Space cannot detach the branch in row's worktree now, "" when it can; it
// takes no locks.
func (b *TaskBoard) donorBusy(ctx context.Context, row model.AdeTaskBranch) (string, error) {
	why := ""
	if busy, err := b.deps.Tasks.HasActiveStepRunOn(row.ID); err != nil {
		return "", err
	} else if busy {
		why = "a run is working on it"
	}
	if why == "" {
		if r, err := b.deps.Tasks.RunningRebaseOn(row.ID); err != nil {
			return "", err
		} else if r != nil {
			why = "a rebase is running on it"
		}
	}
	if why == "" {
		if name := b.claimOn(row.ID); name != "" {
			why = fmt.Sprintf("script run %s is running in it", name)
		}
	}
	if why == "" {
		b.runMu.Lock()
		_, setting := b.setupLive[row.ID]
		b.runMu.Unlock()
		if setting {
			why = "its prepare script is still running"
		}
	}
	if why == "" && b.branchSandboxed(ctx, row) {
		why = "a sandbox runs on it"
	}
	if why == "" {
		open, err := b.runningTUI(func(s model.AdeSession) bool { return s.BranchID == row.ID })
		if err != nil {
			return "", err
		}
		if open != nil {
			why = "an agent session is open on it"
		}
	}
	if why == "" {
		return "", nil
	}
	return fmt.Sprintf("Branch %s is checked out in task %q, where %s. Try again when that ends.", row.Name, b.taskTitleOf(row.TaskID), why), nil
}

const reservedExistingText = "Branch %s belongs to the repo itself (its main or an integration branch). A task cannot check it out."

func toolMessageOf(err error) string {
	var te agentmcp.ToolError
	if errors.As(toolErr(err), &te) {
		return te.Error()
	}
	return err.Error()
}

// rowBusyRefusal refuses while Kira Space works on the branch (sandbox, rebase, prepare script);
// fixed says what stays fixed.
func (b *TaskBoard) rowBusyRefusal(ctx context.Context, sb model.AdeTaskBranch, fixed string) string {
	if b.branchSandboxed(ctx, sb) {
		return fmt.Sprintf("Branch %s runs in a sandbox; %s until that ends.", sb.Name, fixed)
	}
	if r, err := b.deps.Tasks.RunningRebaseOn(sb.ID); err != nil || r != nil {
		return fmt.Sprintf("A rebase runs on %s. Try again when it ends.", sb.Name)
	}
	b.runMu.Lock()
	_, setting := b.setupLive[sb.ID]
	b.runMu.Unlock()
	if setting {
		return fmt.Sprintf("The prepare script is still running on %s. Try again when it ends.", sb.Name)
	}
	return ""
}

func (b *TaskBoard) branchSandboxed(ctx context.Context, sb model.AdeTaskBranch) bool {
	found := false
	b.sandboxTargets.Range(func(_, v any) bool {
		t, ok := v.(sandboxTarget)
		found = ok && t.codeRepoID == sb.CodeRepoID && t.branch == sb.Name
		return !found
	})
	if found {
		return true
	}
	wt := b.worktreePath(ctx, sb)
	b.runMu.Lock()
	defer b.runMu.Unlock()
	for _, live := range b.tuiSandbox {
		if live.sr == nil || live.done {
			continue
		}
		if name, ok := live.sr.policy.Branch[wt]; ok && wt != "" && name == sb.Name {
			return true
		}
	}
	return false
}

func (b *TaskBoard) followTaskLink(ctx context.Context, tc *taskCtx, entry *gitsession.RepoEntry, oldURL, to string) {
	if oldURL == "" || tc.task.HostURL != oldURL {
		return
	}
	next, ok := entry.BranchURL(ctx, to)
	if !ok {
		return
	}
	if _, err := b.deps.Tasks.UpdateTask(tc.task.ID, model.AdeTaskPatch{HostURL: &next}); err != nil {
		slog.Warn("ade: rename task link", "scope", "ade", "task", tc.task.ID, "err", err)
	}
}

// otherWorkOn says why the row's folder is in use by someone else, "" when free: a switch would
// swap files under that work.
func (b *TaskBoard) otherWorkOn(call agentmcp.SpaceCall, sb model.AdeTaskBranch) (string, error) {
	why := ""
	if name := b.claimOn(sb.ID); name != "" {
		why = fmt.Sprintf("script run %s is running in its worktree", name)
	}
	if why == "" && call.RunID == "" {
		if busy, err := b.deps.Tasks.HasActiveStepRunOn(sb.ID); err != nil {
			return "", err
		} else if busy {
			why = "a run is working on it"
		}
	}
	if why == "" {
		// A task-level session (step, review agent) has no BranchID and works in every own
		// worktree.
		other, err := b.runningTUI(func(s model.AdeSession) bool {
			return s.ID != call.SessionID && (s.BranchID == sb.ID || (s.BranchID == "" && s.TaskID == sb.TaskID))
		})
		if err != nil {
			return "", err
		}
		if other != nil {
			why = "another agent session is open on it"
		}
	}
	if why == "" {
		return "", nil
	}
	return fmt.Sprintf("Branch %s cannot change now: %s. Try again when that ends.", sb.Name, why), nil
}

// taskRepoRows are the task's live rows in the repo: the named branch, and the first row of the
// agent's kind awaiting a name.
func taskRepoRows(tc *taskCtx, codeRepoID, branch string) (named, draft *model.AdeTaskBranch) {
	for i, br := range tc.branches {
		if br.CodeRepoID != codeRepoID {
			continue
		}
		switch {
		case br.Name == branch:
			named = &tc.branches[i]
		case br.Name == "" && br.Kind == model.AdeBranchKindMine && draft == nil:
			draft = &tc.branches[i]
		}
	}
	return named, draft
}

func (b *TaskBoard) callSource(tc *taskCtx, call agentmcp.SpaceCall) (source, step string) {
	if call.RunID != "" {
		if run, err := b.deps.Tasks.GetRun(call.RunID); err == nil {
			return sourceRun, stepName(tc, run.StepID)
		}
		return sourceAutomation, ""
	}
	return sourceSession, stepName(tc, call.StepID)
}
