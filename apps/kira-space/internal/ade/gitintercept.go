package ade

import (
	"context"
	"errors"
	"fmt"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"path/filepath"
	"runtime"
	"slices"
	"strings"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/ids"
)

// Plain git for task sessions through exec: PlanGit refuses what the task may not do; RunGit runs
// under the repo lock.

type gitSite int

const (
	siteOwn   gitSite = iota // a folder of one of this task's rows
	siteMain                 // the repo's main checkout
	siteOther                // a worktree of another task
	siteMerge                // the worktree of the integration branch a merge grant names
)

type gitPlanned struct {
	cmd  execcmd.GitCmd
	site gitSite
	dir  string
	tc   *taskCtx
	rec  model.CodeRepo
	nick string
	row  *model.AdeTaskBranch // siteOwn
	call agentmcp.SpaceCall
	// grant is the task's merge grant when this command rides on it.
	grant *mergeGrant
}

// GitExec is the board's git for exec; TaskBoard.RunGit is the sandbox's spawn, so this seam is an
// adapter.
func (b *TaskBoard) GitExec() dbmcp.GitExec { return gitExec{b} }

type gitExec struct{ b *TaskBoard }

func (g gitExec) PlanGit(ctx context.Context, o dbmcp.ApprovalOrigin, argv []string) (dbmcp.GitPlan, error) {
	b := g.b
	ctx = gitOrigin(ctx, o)
	p, err := b.planGit(ctx, o, argv)
	if err != nil {
		return dbmcp.GitPlan{}, err
	}
	return dbmcp.GitPlan{Repo: p.nick, Dir: p.dir}, nil
}

// ProtectedFiles implements dbmcp.GitExec: the task folder's Kira-owned files, as the sandbox
// denies.
func (g gitExec) ProtectedFiles(o dbmcp.ApprovalOrigin) []string {
	if g.b.deps.FilesDir == "" || o.TaskID == "" {
		return nil
	}
	return taskFolderDenyFiles(filepath.Join(g.b.deps.FilesDir, pathSegment(o.TaskID)))
}

// RunGit implements dbmcp.GitExec. A read runs without the repo lock. Any other command plans
// again under it, as the first plan may be minutes old; a network command then runs after the lock
// drops, so a slow remote stalls no other task of the repo.
func (g gitExec) RunGit(ctx context.Context, o dbmcp.ApprovalOrigin, argv []string) (dbmcp.GitOutcome, error) {
	b := g.b
	ctx = gitOrigin(ctx, o)
	first, err := b.planGit(ctx, o, argv)
	if err != nil {
		return dbmcp.GitOutcome{}, err
	}
	p := first
	var mu *sync.Mutex
	if first.cmd.Op != execcmd.GitRead {
		mu = b.repoMutex(first.rec.ID)
		mu.Lock()
		if p, err = b.planGit(ctx, o, argv); err != nil {
			mu.Unlock()
			return dbmcp.GitOutcome{}, err
		}
		if onNetwork(p.cmd.Op) {
			mu.Unlock()
			mu = nil
		}
	}
	out, err := b.runPlanned(ctx, p)
	if mu != nil {
		mu.Unlock()
	}
	if err != nil {
		if ctx.Err() != nil {
			b.reconcileAfterGit(context.WithoutCancel(ctx), p, true)
		}
		return out, err
	}
	if out.ExitCode == 0 && p.cmd.Op != execcmd.GitRead {
		out.Notes = append(out.Notes, b.reconcileAfterGit(ctx, p, false)...)
	}
	if p.cmd.Op == execcmd.GitRebase {
		out.Notes = append(out.Notes, b.afterRebase(ctx, p, out.ExitCode)...)
	}
	b.markStateDirty(p.tc.task.ID, true) // an exec call is agent activity; its effect shows in state.yaml
	return out, nil
}

// onNetwork reports a command that waits on a remote.
func onNetwork(op string) bool {
	switch op {
	case execcmd.GitFetch, execcmd.GitPull, execcmd.GitPush, execcmd.GitPushDelete:
		return true
	}
	return false
}

func gitOrigin(ctx context.Context, o dbmcp.ApprovalOrigin) context.Context {
	return oplog.WithOrigin(ctx, oplog.Origin{Module: oplog.ModuleADE, Trigger: oplog.TriggerMCP, Label: "MCP exec", TaskID: o.TaskID})
}

func (b *TaskBoard) runPlanned(ctx context.Context, p *gitPlanned) (dbmcp.GitOutcome, error) {
	entry, err := b.openRepo(ctx, p.rec.ID)
	if err != nil {
		return dbmcp.GitOutcome{}, err
	}
	kind := gitsession.GitRunWrite
	switch p.cmd.Op {
	case execcmd.GitRead:
		kind = gitsession.GitRunRead
	case execcmd.GitFetch, execcmd.GitPush, execcmd.GitPushDelete:
		kind = gitsession.GitRunRemote
	}
	env := []string{"GIT_EDITOR=true", "GIT_MERGE_AUTOEDIT=no"}
	args := p.cmd.Argv
	var notes []string
	if b.taskSandboxed(ctx, p.tc) {
		// A hook is repo-controlled code a sandboxed agent can write, and exec runs it outside the
		// sandbox.
		args = append([]string{"-c", "core.hooksPath=" + hooksOff}, args...)
		if p.cmd.Op != execcmd.GitRead {
			notes = append(notes, hooksOffNote)
		}
	}
	if p.cmd.Op == execcmd.GitRebase {
		// Config turns on the flags exec refuses on argv; either would move other branches.
		args = append([]string{"-c", "rebase.updateRefs=false", "-c", "rebase.rebaseMerges=false"}, args...)
	}
	res, err := entry.RunGit(ctx, p.dir, args, env, kind)
	if err != nil {
		return dbmcp.GitOutcome{}, err
	}
	return dbmcp.GitOutcome{Stdout: string(res.Stdout), Stderr: string(res.Stderr), ExitCode: res.ExitCode, Truncated: res.StdoutTruncated, Notes: notes}, nil
}

// hooksOffNote tells the agent a skipped hook is not a passed one.
const hooksOffNote = "repo hooks did not run: this task has a sandboxed run, and exec runs git outside the sandbox"

var hooksOff = func() string {
	if runtime.GOOS == "windows" {
		return "NUL"
	}
	return "/dev/null"
}()

func (b *TaskBoard) taskSandboxed(ctx context.Context, tc *taskCtx) bool {
	return slices.ContainsFunc(tc.branches, func(br model.AdeTaskBranch) bool {
		return br.Name != "" && b.branchSandboxed(ctx, br)
	})
}

func (b *TaskBoard) planGit(ctx context.Context, o dbmcp.ApprovalOrigin, argv []string) (*gitPlanned, error) {
	cmd, err := execcmd.ParseGit(argv)
	if err != nil {
		return nil, err
	}
	return b.planGitCmd(ctx, o, cmd)
}

// planGitCmd resolves the site of a parsed command and gates it; exec parses agent argv, state
// actions build their own.
func (b *TaskBoard) planGitCmd(ctx context.Context, o dbmcp.ApprovalOrigin, cmd execcmd.GitCmd) (*gitPlanned, error) {
	tc, err := b.spaceCtx(o.TaskID)
	if err != nil {
		return nil, err
	}
	dir, err := gitFolder(o.Cwd, cmd.Dir)
	if err != nil {
		return nil, err
	}
	p := &gitPlanned{cmd: cmd, tc: tc, dir: dir, call: agentmcp.SpaceCall{TaskID: o.TaskID, RunID: o.RunID, StepID: o.StepID, SessionID: o.SessionID}}
	if err := b.gitSite(ctx, p); err != nil {
		return nil, err
	}
	if err := b.gitGate(ctx, p); err != nil {
		return nil, err
	}
	return p, nil
}

func gitFolder(cwd, dir string) (string, error) {
	switch {
	case dir == "":
		dir = cwd
	case !filepath.IsAbs(dir):
		dir = filepath.Join(cwd, dir)
	}
	if dir == "" {
		return "", errors.New("the session has no folder; pass git -C DIR with a task folder")
	}
	dir = evalDir(dir)
	if st, err := fileservice.Host().Stat(dir); err != nil || !st.Dir {
		return "", fmt.Errorf("folder %s does not exist", dir)
	}
	return dir, nil
}

func evalDir(p string) string {
	p = filepath.Clean(p)
	if r, err := fileservice.Host().Resolve(p); err == nil {
		return r
	}
	return p
}

func within(dir, base string) bool {
	if base == "" {
		return false
	}
	rel, err := filepath.Rel(evalDir(base), dir)
	return err == nil && rel != ".." && !strings.HasPrefix(rel, ".."+string(filepath.Separator))
}

func (b *TaskBoard) gitSite(ctx context.Context, p *gitPlanned) error {
	recs, err := b.deps.CodeRepos.List()
	if err != nil {
		return err
	}
	byID := make(map[string]model.CodeRepo, len(recs))
	for _, r := range recs {
		byID[r.ID] = r
	}
	cache := b.newAttachCache()
	for i, br := range p.tc.branches {
		if br.Name == "" {
			continue
		}
		at, err := cache.worktree(ctx, br)
		if err != nil {
			return err
		}
		for _, path := range []string{at.attached, at.own} {
			if within(p.dir, path) {
				p.site, p.row, p.rec = siteOwn, &p.tc.branches[i], byID[br.CodeRepoID]
				p.nick = repoNick(p.tc, p.rec)
				return nil
			}
		}
	}
	if found, err := b.gitSiteForeign(ctx, p, byID); found || err != nil {
		return err
	}
	for _, rec := range recs {
		if !within(p.dir, rec.Root) {
			continue
		}
		if !slices.ContainsFunc(p.tc.branches, func(br model.AdeTaskBranch) bool { return br.CodeRepoID == rec.ID }) {
			return fmt.Errorf("repo %s is not on this task. Send: state %s", rec.Name, agentmcp.DeclareCall(rec.Name))
		}
		p.site, p.rec, p.nick = siteMain, rec, repoNick(p.tc, rec)
		return nil
	}
	return fmt.Errorf("folder %s is not a registered repo or a task worktree. Run git in a repos[].path or repos[].nextWorktree folder of state.yaml", p.dir)
}

// gitSiteForeign sets the site when the folder is another task's worktree or this task's merge
// folder.
func (b *TaskBoard) gitSiteForeign(ctx context.Context, p *gitPlanned, byID map[string]model.CodeRepo) (bool, error) {
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return false, err
	}
	for _, br := range live {
		if br.TaskID == p.tc.task.ID {
			continue
		}
		if rec, ok := byID[br.CodeRepoID]; ok && within(p.dir, b.ownWorktreePath(rec.Name, br)) {
			p.site, p.rec, p.nick = siteOther, rec, repoNick(p.tc, rec)
			return true, nil
		}
	}
	g, ok := b.mergeGrantOf(p.tc.task.ID)
	if !ok {
		return false, nil
	}
	rec, ok := byID[g.repoID]
	if !ok {
		return false, nil
	}
	folder, err := b.mergeFolder(ctx, g, rec.Root)
	if err != nil || folder == "" || !within(p.dir, folder) {
		return false, err
	}
	p.site, p.rec, p.nick, p.grant = siteMerge, rec, repoNick(p.tc, rec), &g
	return true, nil
}

func repoNick(tc *taskCtx, rec model.CodeRepo) string {
	if n := tc.nick[rec.ID]; n != "" {
		return n
	}
	return rec.Name
}

func (b *TaskBoard) gitGate(ctx context.Context, p *gitPlanned) error {
	c := p.cmd
	if c.Op == execcmd.GitRead {
		return nil
	}
	switch p.site {
	case siteMerge:
		return b.gateMergeSite(ctx, p, *p.grant)
	case siteOther:
		return fmt.Errorf("%s is a worktree of another task; it is read-only here", p.dir)
	case siteMain:
		switch c.Op {
		case execcmd.GitBranchNew, execcmd.GitBranchConfig, execcmd.GitTagNew, execcmd.GitTagDelete,
			execcmd.GitWorktreeAdd, execcmd.GitWorktreeRm, execcmd.GitWorktreePrn, execcmd.GitFetch,
			execcmd.GitBranchDelete, execcmd.GitPushDelete:
		case execcmd.GitBranchRename:
			if c.From == "" {
				return errors.New("branch -m in the main checkout needs OLD NEW: it never renames the main branch")
			}
		case execcmd.GitPush:
			if c.Branch == "" {
				return errors.New("push from the main checkout needs REMOTE BRANCH of a branch on this task")
			}
		default:
			return fmt.Errorf("the main checkout of %s stays on its branch. Add a worktree: git worktree add PATH -b NEW", p.nick)
		}
	}
	switch c.Op {
	case execcmd.GitBranchNew, execcmd.GitWorktreeAdd, execcmd.GitSwitch:
		if err := b.spaceWritable(p.tc); err != nil {
			return err
		}
	}
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return err
	}
	switch c.Op {
	case execcmd.GitSwitch:
		return b.gateSwitch(ctx, p, live)
	case execcmd.GitBranchRename:
		return b.gateRename(ctx, p, live)
	case execcmd.GitRebase:
		if err := b.gateRebase(ctx, p, live); err != nil {
			return err
		}
	case execcmd.GitBranchDelete, execcmd.GitPushDelete:
		if c.Op == execcmd.GitPushDelete {
			if err := b.sandboxRemoteRefusal(ctx, p); err != nil {
				return err
			}
		}
		return b.gateDelete(ctx, p, live)
	case execcmd.GitWorktreeAdd:
		return b.gateWorktreeAdd(ctx, p, live)
	case execcmd.GitWorktreeRm:
		return b.gateWorktreeRm(ctx, p)
	case execcmd.GitFetch, execcmd.GitPull, execcmd.GitPush:
		if err := b.gateRemote(ctx, p, live); err != nil {
			return err
		}
	}
	if (c.Tree() || c.Op == execcmd.GitPull) && p.row != nil {
		if r, err := b.deps.Tasks.RunningRebaseOn(p.row.ID); err != nil || r != nil {
			return fmt.Errorf("a rebase runs on %s. Try again when it ends", p.row.Name)
		}
	}
	return nil
}

func liveRowNamed(live []model.AdeTaskBranch, codeRepoID, name string) (model.AdeTaskBranch, bool) {
	for _, r := range live {
		if r.CodeRepoID == codeRepoID && r.Name == name {
			return r, true
		}
	}
	return model.AdeTaskBranch{}, false
}

func (b *TaskBoard) takenText(live []model.AdeTaskBranch, p *gitPlanned, name string) string {
	other, ok := liveRowNamed(live, p.rec.ID, name)
	if !ok || (p.row != nil && other.ID == p.row.ID) {
		return ""
	}
	return fmt.Sprintf("branch %s is already on task %q", name, b.taskTitleOf(other.TaskID))
}

func (b *TaskBoard) gateSwitch(ctx context.Context, p *gitPlanned, live []model.AdeTaskBranch) error {
	c, sb := p.cmd, p.row
	if sb == nil {
		return errors.New("switch runs in a task worktree")
	}
	if c.Branch == sb.Name {
		return nil
	}
	if sb.Kind != model.AdeBranchKindMine {
		return fmt.Errorf("the branch %s of %s on this task is not yours to change", sb.Name, p.nick)
	}
	if !c.New {
		if text, err := b.reservedBranchText(ctx, p.rec.ID, c.Branch); err != nil {
			return err
		} else if text != "" {
			return fmt.Errorf(reservedExistingText, c.Branch)
		}
	} else if text, err := b.checkNewBranchName(ctx, p.rec, c.Branch); err != nil {
		return err
	} else if text != "" {
		return errors.New(text)
	}
	if text := b.takenText(live, p, c.Branch); text != "" {
		return errors.New(text)
	}
	if text := b.rowBusyRefusal(ctx, *sb, "its branch is fixed"); text != "" {
		return errors.New(text)
	}
	if text, err := b.otherWorkOn(p.call, *sb); err != nil {
		return err
	} else if text != "" {
		return errors.New(text)
	}
	return b.openCRRefusal(ctx, p, sb.Name, "switching")
}

// gateRebase lets a task rebase only its own unshared branch, checked out in its own worktree; the
// mode forms skip the checkout check, git refuses when no rebase runs, and --abort also skips the
// shared-branch rules.
func (b *TaskBoard) gateRebase(ctx context.Context, p *gitPlanned, live []model.AdeTaskBranch) error {
	sb := p.row
	if sb == nil {
		return errors.New("git rebase runs in a task worktree of your own branch")
	}
	if sb.Kind != model.AdeBranchKindMine {
		return fmt.Errorf("the branch %s of %s on this task is not yours to change", sb.Name, p.nick)
	}
	if p.cmd.Mode != "abort" {
		if sb.Adopted || countNamed(live, p.rec.ID, sb.Name) != 1 {
			return fmt.Errorf("branch %s is shared with another row; it is never rebased here", sb.Name)
		}
		if text, err := b.reservedBranchText(ctx, p.rec.ID, sb.Name); err != nil {
			return err
		} else if text != "" {
			return fmt.Errorf(reservedExistingText, sb.Name)
		}
	}
	if p.cmd.Mode != "" {
		b.dropStaleAgentRebase(ctx, p)
	} else {
		entry, err := b.openRepo(ctx, p.rec.ID)
		if err != nil {
			return err
		}
		inv, err := entry.BranchInventory(ctx)
		if err != nil {
			return err
		}
		if headIn(inv, p.dir) != sb.Name {
			return fmt.Errorf("git rebase rebases the checked-out branch: run it in the root of the worktree that has %s checked out", sb.Name)
		}
	}
	if text := b.rowBusyRefusal(ctx, *sb, "its branch is fixed"); text != "" {
		return errors.New(text)
	}
	if text, err := b.otherWorkOn(p.call, *sb); err != nil {
		return err
	} else if text != "" {
		return errors.New(text)
	}
	return nil
}

func (b *TaskBoard) openCRRefusal(ctx context.Context, p *gitPlanned, branch, what string) error {
	entry, err := b.openRepo(ctx, p.rec.ID)
	if err != nil {
		return err
	}
	if res := entry.ResolveBranchChangeRequest(ctx, branch); res.Kind == "ok" {
		for _, cr := range res.ChangeRequests {
			if cr.State == "open" {
				return fmt.Errorf("branch %s has an open change request (#%d). %s it would orphan the request; close or retarget it first", branch, cr.Number, capFirst(what))
			}
		}
	}
	return nil
}

func capFirst(s string) string {
	if s == "" {
		return s
	}
	return strings.ToUpper(s[:1]) + s[1:]
}

func (b *TaskBoard) gateRename(ctx context.Context, p *gitPlanned, live []model.AdeTaskBranch) error {
	c, sb := p.cmd, p.row
	from := c.From
	if from == "" && sb != nil {
		from = sb.Name
	}
	if text, err := b.checkNewBranchName(ctx, p.rec, c.Branch); err != nil {
		return err
	} else if text != "" {
		return errors.New(text)
	}
	if text, err := b.reservedBranchText(ctx, p.rec.ID, from); err != nil {
		return err
	} else if text != "" {
		return fmt.Errorf("%q cannot be renamed: it belongs to the repo", from)
	}
	if text := b.takenText(live, p, c.Branch); text != "" {
		return errors.New(text)
	}
	row, ok := liveRowNamed(live, p.rec.ID, from)
	if !ok {
		return nil
	}
	if row.TaskID != p.tc.task.ID || row.Kind != model.AdeBranchKindMine {
		return fmt.Errorf("branch %s is on task %q; it is not yours to rename", from, b.taskTitleOf(row.TaskID))
	}
	if n := countNamed(live, p.rec.ID, from); n > 1 {
		return fmt.Errorf("branch %s is also on another task; it cannot be renamed while shared", from)
	}
	if text := b.rowBusyRefusal(ctx, row, "its name is fixed"); text != "" {
		return errors.New(text)
	}
	if text, err := b.otherWorkOn(p.call, row); err != nil {
		return err
	} else if text != "" {
		return errors.New(text)
	}
	return b.openCRRefusal(ctx, p, from, "renaming")
}

func countNamed(live []model.AdeTaskBranch, codeRepoID, name string) int {
	n := 0
	for _, r := range live {
		if r.CodeRepoID == codeRepoID && r.Name == name {
			n++
		}
	}
	return n
}

func (b *TaskBoard) gateDelete(ctx context.Context, p *gitPlanned, live []model.AdeTaskBranch) error {
	for _, name := range p.cmd.Names {
		if text, err := b.reservedBranchText(ctx, p.rec.ID, name); err != nil {
			return err
		} else if text != "" {
			return fmt.Errorf("%q belongs to the repo; it is never deleted", name)
		}
		for _, r := range live {
			if r.CodeRepoID == p.rec.ID && r.Name == name && r.TaskID != p.tc.task.ID {
				return fmt.Errorf("branch %s is on task %q; it is not yours to delete", name, b.taskTitleOf(r.TaskID))
			}
		}
	}
	if p.cmd.Op == execcmd.GitBranchDelete {
		return b.gateLocalDelete(ctx, p, live)
	}
	if p.cmd.Op == execcmd.GitPushDelete && p.cmd.Branch != "" {
		if text, err := b.reservedBranchText(ctx, p.rec.ID, p.cmd.Branch); err != nil {
			return err
		} else if text != "" {
			return fmt.Errorf("%q belongs to the repo; it is never deleted", p.cmd.Branch)
		}
		r, ok := liveRowNamed(live, p.rec.ID, p.cmd.Branch)
		switch {
		case ok && r.TaskID != p.tc.task.ID:
			return fmt.Errorf("branch %s is on task %q; it is not yours to delete", p.cmd.Branch, b.taskTitleOf(r.TaskID))
		case ok && r.Kind == model.AdeBranchKindMine:
			return nil
		}
		return b.gateRemoteDelete(ctx, p, live)
	}
	return nil
}

// gateRemoteDelete lets a remote branch go only when it is the upstream of one of this task's own
// branches: a renamed branch keeps its old remote name as upstream.
func (b *TaskBoard) gateRemoteDelete(ctx context.Context, p *gitPlanned, live []model.AdeTaskBranch) error {
	entry, err := b.openRepo(ctx, p.rec.ID)
	if err != nil {
		return err
	}
	inv, err := entry.BranchInventory(ctx)
	if err != nil {
		return err
	}
	for _, ref := range inv {
		if ref.Remote != "" || ref.Upstream == "" {
			continue
		}
		if r, ok := liveRowNamed(live, p.rec.ID, ref.Short); ok && r.TaskID == p.tc.task.ID && r.Kind == model.AdeBranchKindMine &&
			strings.HasSuffix(ref.Upstream, "/"+p.cmd.Remote+"/"+p.cmd.Branch) {
			return nil
		}
	}
	return fmt.Errorf("branch %s is not a branch of this task; only a task's own branch is deleted on the remote", p.cmd.Branch)
}

// gateLocalDelete refuses a local branch that tracks a remote branch unless it is this task's
// own: such a branch is likely someone's pushed work.
func (b *TaskBoard) gateLocalDelete(ctx context.Context, p *gitPlanned, live []model.AdeTaskBranch) error {
	entry, err := b.openRepo(ctx, p.rec.ID)
	if err != nil {
		return err
	}
	inv, err := entry.BranchInventory(ctx)
	if err != nil {
		return err
	}
	for _, name := range p.cmd.Names {
		if r, ok := liveRowNamed(live, p.rec.ID, name); ok && r.TaskID == p.tc.task.ID && r.Kind == model.AdeBranchKindMine {
			continue
		}
		for _, ref := range inv {
			if ref.Remote == "" && ref.Short == name && ref.Upstream != "" {
				return fmt.Errorf("branch %s tracks %s; only a task's own branch with an upstream is deleted", name, strings.TrimPrefix(ref.Upstream, "refs/remotes/"))
			}
		}
	}
	return nil
}

// NextWorktreePath is a fresh folder an agent may give git worktree add; stable until a folder
// exists, so state.yaml does not change per write.
func (b *TaskBoard) NextWorktreePath(repoName string) string {
	parent := filepath.Join(WorktreesBase(b.deps.HomeDir), pathSegment(repoName))
	if v, ok := b.nextWT.Load(parent); ok {
		if ok, err := fileservice.Host().Exists(v.(string)); err == nil && !ok {
			return v.(string)
		}
	}
	path := b.freshWorktreePath(parent)
	b.nextWT.Store(parent, path)
	return path
}

func (b *TaskBoard) freshWorktreePath(parent string) string {
	for range maxWorktreeDirTry {
		path := filepath.Join(parent, ids.New(ids.Worktree))
		if ok, err := fileservice.Host().Exists(path); err == nil && !ok {
			return path
		}
	}
	return filepath.Join(parent, ids.New(ids.Worktree))
}

func (b *TaskBoard) gateWorktreeAdd(ctx context.Context, p *gitPlanned, live []model.AdeTaskBranch) error {
	c := p.cmd
	path := c.Path
	if !filepath.IsAbs(path) {
		path = filepath.Join(p.dir, path)
	}
	path = filepath.Clean(path)
	parent := filepath.Join(WorktreesBase(b.deps.HomeDir), pathSegment(p.rec.Name))
	if filepath.Dir(path) != parent || !ids.Is(ids.Worktree, filepath.Base(path)) {
		return fmt.Errorf("worktree path must be a fresh %s/wt_XXXXXXXXXX. Use %s", parent, b.NextWorktreePath(p.rec.Name))
	}
	if ok, err := fileservice.Host().Exists(path); err == nil && ok {
		return fmt.Errorf("%s exists. Use %s", path, b.NextWorktreePath(p.rec.Name))
	}
	if c.Branch == "" {
		return errors.New("git worktree add needs -b NEW or an existing BRANCH: the task's branch is named by it")
	}
	if c.New {
		if text, err := b.checkNewBranchName(ctx, p.rec, c.Branch); err != nil {
			return err
		} else if text != "" {
			return errors.New(text)
		}
		return nil
	}
	if g, ok := b.mergeGrantOf(p.tc.task.ID); ok && g.repoID == p.rec.ID && c.Branch == g.target {
		// The merge's own worktree: adopted as nobody's branch row.
		p.grant = &g
		return nil
	}
	if text, err := b.reservedBranchText(ctx, p.rec.ID, c.Branch); err != nil {
		return err
	} else if text != "" {
		return fmt.Errorf(reservedExistingText, c.Branch)
	}
	if r, ok := liveRowNamed(live, p.rec.ID, c.Branch); ok && r.TaskID != p.tc.task.ID {
		return fmt.Errorf("branch %s is already on task %q", c.Branch, b.taskTitleOf(r.TaskID))
	}
	return nil
}

func (b *TaskBoard) ownFolderRow(p *gitPlanned, path string) (model.AdeTaskBranch, bool) {
	for _, br := range p.tc.branches {
		if own := b.ownWorktreePath(p.rec.Name, br); own != "" && filepath.Clean(own) == path {
			return br, true
		}
	}
	return model.AdeTaskBranch{}, false
}

func (b *TaskBoard) gateWorktreeRm(ctx context.Context, p *gitPlanned) error {
	path := p.cmd.Path
	if !filepath.IsAbs(path) {
		path = filepath.Join(p.dir, path)
	}
	path = evalDir(path)
	row, ok := b.ownFolderRow(p, path)
	if !ok {
		return fmt.Errorf("%s is not a worktree of this task; only the task's own worktrees are removed", path)
	}
	if text := b.rowBusyRefusal(ctx, row, "its worktree stays"); text != "" {
		return errors.New(text)
	}
	if text, err := b.otherWorkOn(p.call, row); err != nil {
		return err
	} else if text != "" {
		return errors.New(strings.Replace(text, " cannot change now", " cannot lose its worktree now", 1))
	}
	return nil
}

// sandboxRemoteRefusal refuses a remote command while a sandboxed run holds any branch of the task.
func (b *TaskBoard) sandboxRemoteRefusal(ctx context.Context, p *gitPlanned) error {
	if b.taskSandboxed(ctx, p.tc) {
		return errors.New("a sandboxed run cannot fetch, pull or push. Use state remote.fetch or branch.push")
	}
	return nil
}

// gateRemote refuses fetch, pull and push for a sandboxed task, and pushes of other tasks' or
// reserved branches.
func (b *TaskBoard) gateRemote(ctx context.Context, p *gitPlanned, live []model.AdeTaskBranch) error {
	if err := b.sandboxRemoteRefusal(ctx, p); err != nil {
		return err
	}
	if p.cmd.Op != execcmd.GitPush || p.cmd.Branch == "" {
		return nil
	}
	if g, ok := b.mergeGrantOf(p.tc.task.ID); ok && g.repoID == p.rec.ID && g.pushesTarget(p.cmd) {
		return nil
	}
	src := p.cmd.Branch
	if r, ok := liveRowNamed(live, p.rec.ID, src); !ok || r.TaskID != p.tc.task.ID {
		return fmt.Errorf("push needs a branch on this task; %s is not one", src)
	}
	for _, name := range []string{src, p.cmd.From} {
		if name == "" {
			continue
		}
		if text, err := b.reservedBranchText(ctx, p.rec.ID, name); err != nil {
			return err
		} else if text != "" {
			return fmt.Errorf("%q belongs to the repo; it is never pushed to", name)
		}
		if r, ok := liveRowNamed(live, p.rec.ID, name); ok && r.TaskID != p.tc.task.ID {
			return fmt.Errorf("branch %s is on task %q; it is not yours to push", name, b.taskTitleOf(r.TaskID))
		}
	}
	return nil
}
