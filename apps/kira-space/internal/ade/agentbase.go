package ade

import (
	"context"
	"fmt"
	"slices"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
)

// An agent that rebases its own branch onto another base tells Kira through exec git (the rebase
// target) or state branch.base; git verifies the branch holds the base before it is stored.

const baseRecordHint = "Record it with state branch.base when the branch is rebased onto a branch"

// pushedAfterRebaseNote says how a rebased, already pushed branch reaches the remote: exec never
// force pushes.
const pushedAfterRebaseNote = "the branch was pushed before: push it with the board's Force push (the user) or state branch.push {force} in a sandboxed run; exec git does not force push"

func (b *TaskBoard) forgetAgentRebase(rowID string) { b.agentRebase.Delete(rowID) }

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
		return "", "", invalid("the branch is not created yet: git worktree add -b NEW START sets its base")
	}
	if r, err := b.deps.Tasks.RunningRebaseOn(row.ID); err != nil || r != nil {
		return "", "", invalid("a rebase runs on %s. Try again when it ends", row.Name)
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

// afterRebase records the base an exec rebase moved the row to, once the rebase completes.
func (b *TaskBoard) afterRebase(ctx context.Context, p *gitPlanned, exit int) []string {
	row := p.row
	if row == nil {
		return nil
	}
	c := p.cmd
	if c.Mode == "abort" {
		if exit == 0 {
			b.forgetAgentRebase(row.ID)
		}
		return nil
	}
	inProgress := b.rebaseInProgress(ctx, p)
	if exit != 0 {
		if c.Mode == "" && inProgress && c.Onto != "" {
			b.agentRebase.Store(row.ID, c.Onto)
			return []string{fmt.Sprintf("rebase stopped on conflicts: resolve, git add, then git rebase --continue; Kira records base %s when it completes", c.Onto)}
		}
		return nil
	}
	if inProgress {
		return nil
	}
	if c.Mode == "" {
		b.forgetAgentRebase(row.ID)
	}
	target := c.Onto
	if c.Mode != "" {
		v, ok := b.agentRebase.LoadAndDelete(row.ID)
		if !ok {
			return append([]string{"base unchanged: Kira did not see the rebase start. " + baseRecordHint}, b.pushedNote(ctx, p)...)
		}
		target = v.(string)
	}
	var notes []string
	if _, note, err := b.recordAgentBase(ctx, p.tc.task.ID, row.ID, target); err != nil {
		notes = append(notes, "base unchanged: "+trimInvalid(err)+". "+baseRecordHint)
	} else {
		notes = append(notes, note)
	}
	return append(notes, b.pushedNote(ctx, p)...)
}

func (b *TaskBoard) rebaseInProgress(ctx context.Context, p *gitPlanned) bool {
	return b.rebaseOp(ctx, p) != nil
}

// rebaseOp is the rebase running in the worktree of p, nil when none.
func (b *TaskBoard) rebaseOp(ctx context.Context, p *gitPlanned) *gitpreflight.InProgressOperation {
	entry, err := b.openRepo(ctx, p.rec.ID)
	if err != nil {
		return nil
	}
	status, err := entry.WorktreeStatus(ctx, p.dir)
	if err != nil {
		return nil
	}
	if op := entry.WorktreeInProgress(p.dir, status); op != nil && op.Kind == gitpreflight.InProgressRebase {
		return op
	}
	return nil
}

// dropStaleAgentRebase forgets the remembered target unless it is the onto of the rebase now
// running: a rebase ended or started outside exec leaves it behind.
func (b *TaskBoard) dropStaleAgentRebase(ctx context.Context, p *gitPlanned) {
	v, ok := b.agentRebase.Load(p.row.ID)
	if !ok {
		return
	}
	if op := b.rebaseOp(ctx, p); op != nil && op.OtherSha != nil {
		if entry, err := b.openRepo(ctx, p.rec.ID); err == nil {
			if inv, err := entry.BranchInventory(ctx); err == nil && tipOfRef(inv, v.(string)) == *op.OtherSha {
				return
			}
		}
	}
	b.forgetAgentRebase(p.row.ID)
}

// tipOfRef is the tip of the branch a rebase target spells, "" when none matches.
func tipOfRef(inv []porcelain.InventoryRef, ref string) string {
	ref = strings.TrimPrefix(ref, "refs/heads/")
	ref = strings.TrimPrefix(ref, "refs/remotes/")
	for _, r := range inv {
		if r.Short == ref || (r.Remote != "" && r.Remote+"/"+r.Short == ref) {
			return r.Tip
		}
	}
	return ""
}

func (b *TaskBoard) pushedNote(ctx context.Context, p *gitPlanned) []string {
	entry, err := b.openRepo(ctx, p.rec.ID)
	if err != nil {
		return nil
	}
	inv, err := entry.BranchInventory(ctx)
	if err != nil {
		return nil
	}
	for _, r := range inv {
		if r.Remote == "" && r.Short == p.row.Name && r.Upstream != "" {
			return []string{pushedAfterRebaseNote}
		}
	}
	return nil
}

// SetAgentBase implements agentmcp.SpaceTools: state branch.base for a rebase done outside exec.
func (b *TaskBoard) SetAgentBase(ctx context.Context, call agentmcp.SpaceCall, args agentmcp.SetBaseArgs) (agentmcp.SetBaseResult, error) {
	tc, err := b.spaceCtx(call.TaskID)
	if err != nil {
		return agentmcp.SetBaseResult{}, err
	}
	_, cfgs, err := b.registeredCandidates()
	if err != nil {
		return agentmcp.SetBaseResult{}, err
	}
	repoID := ""
	if args.Repo != "" {
		if repoID, err = resolveRepoRef(args.Repo, b.taskCandidates(tc, cfgs), "task"); err != nil {
			return agentmcp.SetBaseResult{}, err
		}
	}
	var rows []model.AdeTaskBranch
	for _, br := range tc.branches {
		if br.Kind == model.AdeBranchKindMine && br.Name != "" && (repoID == "" || br.CodeRepoID == repoID) && (args.Branch == "" || br.Name == args.Branch) {
			rows = append(rows, br)
		}
	}
	switch {
	case len(rows) == 0:
		return agentmcp.SetBaseResult{}, agentmcp.ToolError("No created branch of yours matches on this task. A branch not yet in git gets its base from git worktree add -b NEW START.")
	case len(rows) > 1 && args.Branch != "":
		return agentmcp.SetBaseResult{}, agentmcp.ToolError(fmt.Sprintf("Branch %q is on several repos of this task; name the repo.", args.Branch))
	case len(rows) > 1 && repoID != "":
		return agentmcp.SetBaseResult{}, agentmcp.ToolError(fmt.Sprintf("Repo %s has several branches on this task; name one.", args.Repo))
	case len(rows) > 1:
		return agentmcp.SetBaseResult{}, agentmcp.ToolError("This task has several branches; name the repo and branch.")
	}
	row := rows[0]
	shown, _, err := b.recordAgentBase(ctx, call.TaskID, row.ID, args.Base)
	if err != nil {
		return agentmcp.SetBaseResult{}, toolErr(err)
	}
	return agentmcp.SetBaseResult{Repo: tc.nick[row.CodeRepoID], Branch: row.Name, Base: shown}, nil
}
