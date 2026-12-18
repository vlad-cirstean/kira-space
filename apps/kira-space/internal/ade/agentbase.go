package ade

import (
	"context"
	"fmt"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
)

// An agent rebases in Bash and tells Kira with state branch.base; Kira never infers it. Git
// verifies the branch holds the base before it is stored.

// baseChoiceOf turns a ref spelling into a base choice; false for anything that names no branch
// (a SHA, HEAD~2, a tag).
func baseChoiceOf(sc *boardCtx, ref string) (adewire.BaseChoice, bool) {
	name := strings.TrimSpace(ref)
	if name == "" {
		return adewire.BaseChoice{}, false
	}
	name = strings.TrimPrefix(name, "refs/heads/")
	name = strings.TrimPrefix(name, "refs/remotes/")
	if first, rest, ok := strings.Cut(name, "/"); ok && rest != "" && slices.ContainsFunc(sc.inv, func(r porcelain.InventoryRef) bool { return r.Remote == first }) {
		name = rest
	}
	if name == sc.mainName || strings.TrimPrefix(sc.mainFull, "refs/heads/") == name {
		return adewire.BaseChoice{}, true
	}
	if _, ok := sc.byName[name]; ok {
		return adewire.BaseChoice{Ref: name}, true
	}
	if _, ok := resolveBaseRow(sc.inv, name, sc.remote); ok {
		return adewire.BaseChoice{Ref: name}, true
	}
	return adewire.BaseChoice{}, false
}

// recordAgentBase stores ref as the base of a created branch of the task once git shows the
// branch holds the base's tip. It returns the stored base's display name and a note for the agent.
func (b *TaskBoard) recordAgentBase(ctx context.Context, taskID, rowID, ref string) (base, note string, err error) {
	mu := b.taskMu(taskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.loadTaskCtx(taskID)
	if err != nil {
		return "", "", err
	}
	row, ok := tc.branch(rowID)
	switch {
	case !ok:
		return "", "", invalid("the branch is no longer on this task")
	case row.Kind != model.AdeBranchKindMine:
		return "", "", invalid("the branch %s is not yours to change", row.Name)
	case row.Name == "":
		return "", "", invalid("the branch is not created yet: state worktree.add {base} sets its base")
	}
	var shown string
	sc, err := b.applyBaseChoice(ctx, row, tc.nick[row.CodeRepoID], func(sc *boardCtx) (adewire.BaseChoice, error) {
		choice, ok := baseChoiceOf(sc, ref)
		if !ok {
			return adewire.BaseChoice{}, invalid("%q names no branch of %s", ref, tc.nick[row.CodeRepoID])
		}
		return choice, nil
	}, func(entry *gitsession.RepoEntry, sc *boardCtx, t baseTarget) error {
		shown = t.display(sc.mainName)
		if !t.ok {
			return invalid("base %s has no tip to check yet", shown)
		}
		tip := ""
		for _, r := range sc.inv {
			if r.Remote == "" && r.Short == row.Name {
				tip = r.Tip
			}
		}
		if tip == "" {
			return invalid("branch %s is not in the repo", row.Name)
		}
		contains, err := entry.IsAncestor(ctx, t.tip, tip)
		if err != nil {
			return err
		}
		if !contains {
			return invalid("branch %s does not contain base %s (tip %s): rebase onto it first", row.Name, shown, shortSHA(t.tip))
		}
		return nil
	}, false)
	if err != nil {
		return "", "", err
	}
	b.notifyBoard()
	b.markStateDirty(taskID, true)
	note = fmt.Sprintf("base of %s is now %s", row.Name, shown)
	if kids := descendants(sc.byID, row.ID); len(kids) > 0 {
		var names []string
		for id := range kids {
			names = append(names, cmpNonEmpty(sc.byID[id].Name, "an unnamed branch"))
		}
		slices.Sort(names)
		note += fmt.Sprintf("; stacked branches %s still sit on the old tip", strings.Join(names, ", "))
	}
	return shown, note, nil
}

func shortSHA(s string) string {
	if len(s) > 7 {
		return s[:7]
	}
	return s
}

// SetAgentBase implements agentmcp.SpaceTools: state branch.base after a rebase in Bash.
func (b *TaskBoard) SetAgentBase(ctx context.Context, call agentmcp.SpaceCall, args agentmcp.SetBaseArgs) (res agentmcp.SetBaseResult, err error) {
	err = b.reconcileOnMiss(ctx, call, missHint{repo: args.Repo}, func() error {
		tc, err := b.spaceCtx(call.TaskID)
		if err != nil {
			return err
		}
		row, err := b.pickMineRow(tc, args.Repo, args.Branch, "No created branch of yours matches on this task. A branch not yet in git gets its base from state worktree.add {base}.", "")
		if err != nil {
			return err
		}
		shown, _, err := b.recordAgentBase(ctx, call.TaskID, row.ID, args.Base)
		if err != nil {
			return toolErr(err)
		}
		res = agentmcp.SetBaseResult{Repo: tc.nick[row.CodeRepoID], Branch: row.Name, Base: shown}
		return nil
	})
	return res, err
}

// pickMineRow is the one created branch of the task's own that repo and branch name; both may be
// empty when the task has just one. several, when set, is the format of the refusal for a repo
// with several rows.
func (b *TaskBoard) pickMineRow(tc *taskCtx, repo, branch, none, several string) (model.AdeTaskBranch, error) {
	_, cfgs, err := b.registeredCandidates()
	if err != nil {
		return model.AdeTaskBranch{}, err
	}
	repoID := ""
	if repo != "" {
		if repoID, err = resolveRepoRef(repo, b.taskCandidates(tc, cfgs), "task"); err != nil {
			return model.AdeTaskBranch{}, err
		}
	}
	var rows []model.AdeTaskBranch
	for _, br := range tc.branches {
		if br.Kind == model.AdeBranchKindMine && br.Name != "" && (repoID == "" || br.CodeRepoID == repoID) && (branch == "" || br.Name == branch) {
			rows = append(rows, br)
		}
	}
	switch {
	case len(rows) == 0:
		return model.AdeTaskBranch{}, rowMiss{none}
	case len(rows) > 1 && branch != "":
		return model.AdeTaskBranch{}, agentmcp.ToolError(fmt.Sprintf("Branch %q is on several repos of this task; name the repo.", branch))
	case len(rows) > 1 && repoID != "" && several != "":
		return model.AdeTaskBranch{}, agentmcp.ToolError(fmt.Sprintf(several, repo))
	case len(rows) > 1 && repoID != "":
		return model.AdeTaskBranch{}, agentmcp.ToolError(fmt.Sprintf("Repo %s has several branches on this task; name one.", repo))
	case len(rows) > 1:
		return model.AdeTaskBranch{}, agentmcp.ToolError("This task has several branches; name the repo and branch.")
	}
	return rows[0], nil
}
