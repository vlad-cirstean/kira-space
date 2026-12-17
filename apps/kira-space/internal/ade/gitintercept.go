package ade

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"path/filepath"
	"runtime"
	"slices"
	"strings"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/ids"
)

// Network git for task sessions through exec, and the git behind the state bookkeeping actions:
// planGitCmd refuses what the task may not do; runGit runs under the repo lock.

type gitSite int

const (
	siteOwn   gitSite = iota // a folder of one of this task's rows
	siteMain                 // the repo's main checkout
	siteOther                // a worktree of another task
	siteMerge                // the worktree of the integration branch a merge grant names
	siteClone                // a clone of the task's clones folder; no repo of Kira's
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

// RunGit implements dbmcp.GitExec.
func (g gitExec) RunGit(ctx context.Context, o dbmcp.ApprovalOrigin, argv []string) (dbmcp.GitOutcome, error) {
	ctx = gitOrigin(ctx, o)
	return g.b.runGit(ctx, func() (*gitPlanned, error) { return g.b.planGit(ctx, o, argv) })
}

// runGit runs one planned command. A read runs without the repo lock. Any other command plans
// again under it, as the first plan may be minutes old; a network command then runs after the lock
// drops, so a slow remote stalls no other task of the repo. A clone site has no repo to lock.
func (b *TaskBoard) runGit(ctx context.Context, plan func() (*gitPlanned, error)) (dbmcp.GitOutcome, error) {
	first, err := plan()
	if err != nil {
		return dbmcp.GitOutcome{}, err
	}
	p := first
	var mu *sync.Mutex
	if first.cmd.Op != execcmd.GitRead && first.site != siteClone {
		mu = b.repoMutex(first.rec.ID)
		mu.Lock()
		if p, err = plan(); err != nil {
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
		if ctx.Err() != nil && p.site != siteClone {
			b.afterGit(context.WithoutCancel(ctx), p, true)
		}
		return out, err
	}
	if out.ExitCode == 0 && p.cmd.Op != execcmd.GitRead && p.site != siteClone {
		out.Notes = append(out.Notes, b.afterGit(ctx, p, false)...)
	}
	b.markStateDirty(p.tc.task.ID, true) // a git call is agent activity; its effect shows in state.yaml
	return out, nil
}

// onNetwork reports a command that waits on a remote.
func onNetwork(op string) bool {
	switch op {
	case execcmd.GitFetch, execcmd.GitPull, execcmd.GitPush, execcmd.GitPushDelete, execcmd.GitClone:
		return true
	}
	return false
}

func gitOrigin(ctx context.Context, o dbmcp.ApprovalOrigin) context.Context {
	return oplog.WithOrigin(ctx, oplog.Origin{Module: oplog.ModuleADE, Trigger: oplog.TriggerMCP, Label: "MCP exec", TaskID: o.TaskID})
}

func (b *TaskBoard) runPlanned(ctx context.Context, p *gitPlanned) (dbmcp.GitOutcome, error) {
	env := []string{"GIT_EDITOR=true", "GIT_MERGE_AUTOEDIT=no"}
	args := p.cmd.Argv
	var notes []string
	if taskHardened(p.tc) {
		// A hook is repo-controlled code a sandboxed agent can write, and exec runs it outside the
		// sandbox.
		args = append([]string{"-c", "core.hooksPath=" + hooksOff}, args...)
		if p.cmd.Op != execcmd.GitRead {
			notes = append(notes, hooksOffNote)
		}
	}
	if p.cmd.Op == execcmd.GitPush {
		// A bare --force-with-lease after a fetch still refuses a remote commit the agent never
		// saw.
		args = append([]string{"-c", "push.useForceIfIncludes=true"}, args...)
	}
	if p.site == siteClone {
		return b.runLoose(ctx, p, args, env, notes)
	}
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
	res, err := entry.RunGit(ctx, p.dir, args, env, kind)
	if err != nil {
		return dbmcp.GitOutcome{}, err
	}
	return dbmcp.GitOutcome{Stdout: string(res.Stdout), Stderr: string(res.Stderr), ExitCode: res.ExitCode, Truncated: res.StdoutTruncated, Notes: notes}, nil
}

// hooksOffNote tells the agent a skipped hook is not a passed one.
const hooksOffNote = "repo hooks did not run: this task's sandbox is hardened, and exec runs git outside the sandbox"

var hooksOff = func() string {
	if runtime.GOOS == "windows" {
		return "NUL"
	}
	return "/dev/null"
}()

// taskHardened is the owner's opt-in: a sandboxed task whose sandbox asks for the hardening extras.
func taskHardened(tc *taskCtx) bool {
	return tc.task.SandboxHarden && tc.task.SandboxAccess != adewire.SandboxOff
}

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
	call := agentmcp.SpaceCall{TaskID: o.TaskID, RunID: o.RunID, StepID: o.StepID, SessionID: o.SessionID}
	if cmd.Op == execcmd.GitClone {
		return b.planClone(ctx, tc, call, cmd)
	}
	dir, err := gitFolder(o.Cwd, cmd.Dir)
	if err != nil {
		return nil, err
	}
	p := &gitPlanned{cmd: cmd, tc: tc, dir: dir, call: call}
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

// cloneNameOf is the clone of the task that dir is in or below, "" for anything else. The clones
// folder itself and a folder with no clone's .git are not sites: git there would discover a repo
// further up.
func (b *TaskBoard) cloneNameOf(taskID, dir string) string {
	root := b.cloneRoot(taskID)
	if root == "" || !within(dir, root) {
		return ""
	}
	rel, err := filepath.Rel(evalDir(root), dir)
	if err != nil || rel == "." {
		return ""
	}
	name, _, _ := strings.Cut(rel, string(filepath.Separator))
	if ok, err := fileservice.Host().Exists(filepath.Join(evalDir(root), name, ".git")); err != nil || !ok {
		return ""
	}
	return name
}

func (b *TaskBoard) gitSite(ctx context.Context, p *gitPlanned) error {
	if name := b.cloneNameOf(p.tc.task.ID, p.dir); name != "" {
		p.site, p.nick = siteClone, name
		return nil
	}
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
	return fmt.Errorf("folder %s is not a registered repo or a task worktree. Run git in a repos[].path or repos[].worktree folder of state.yaml, or a folder of your clones", p.dir)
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
	switch p.site {
	case siteClone:
		return b.gateCloneSite(ctx, p)
	case siteMerge:
		return b.gateMergeSite(ctx, p, *p.grant)
	}
	if c.Op == execcmd.GitRead {
		return nil
	}
	switch p.site {
	case siteOther:
		return fmt.Errorf("%s is a worktree of another task; it is read-only here", p.dir)
	case siteMain:
		switch c.Op {
		case execcmd.GitWorktreeAdd, execcmd.GitFetch, execcmd.GitPushDelete:
		case execcmd.GitPush:
			if c.Branch == "" {
				return errors.New("push from the main checkout needs REMOTE BRANCH of a branch on this task")
			}
			if c.Lease {
				return fmt.Errorf("force push runs in your own worktree of the branch, not in the main checkout of %s", p.nick)
			}
		default:
			return fmt.Errorf("the main checkout of %s stays on its branch. Add a worktree with state worktree.add", p.nick)
		}
	}
	switch c.Op {
	case execcmd.GitWorktreeAdd, execcmd.GitSwitch:
		if err := b.spaceWritable(ctx, p.tc); err != nil {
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
	case execcmd.GitPushDelete:
		if err := b.sandboxRemoteRefusal(ctx, p); err != nil {
			return err
		}
		return b.gatePushDelete(ctx, p, live)
	case execcmd.GitWorktreeAdd:
		return b.gateWorktreeAdd(ctx, p, live)
	case execcmd.GitFetch, execcmd.GitPull, execcmd.GitPush:
		if err := b.gateRemote(ctx, p, live); err != nil {
			return err
		}
	}
	return nil
}

// gateCloneSite lets a clone take reads, fetch and pull only; the agent works on a repo by
// declaring it.
func (b *TaskBoard) gateCloneSite(ctx context.Context, p *gitPlanned) error {
	switch p.cmd.Op {
	case execcmd.GitRead:
		return nil
	case execcmd.GitFetch, execcmd.GitPull:
		return b.sandboxRemoteRefusal(ctx, p)
	}
	return errors.New("a clone is read only; declare it with state repo.declare to work on it")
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

// gatePushDelete lets a task delete on the remote only its own branch, or the upstream of one.
func (b *TaskBoard) gatePushDelete(ctx context.Context, p *gitPlanned, live []model.AdeTaskBranch) error {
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

// newWorktreePath is a fresh folder for a worktree of repoName.
func (b *TaskBoard) newWorktreePath(repoName string) string {
	return b.freshWorktreePath(filepath.Join(WorktreesBase(b.deps.HomeDir), pathSegment(repoName)))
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
		return fmt.Errorf("worktree path must be a fresh %s/wt_XXXXXXXXXX", parent)
	}
	if ok, err := fileservice.Host().Exists(path); err == nil && ok {
		return fmt.Errorf("%s exists", path)
	}
	if c.Branch == "" {
		return errors.New("worktree.add needs a branch")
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

// sandboxRemoteRefusal refuses a remote command while a sandboxed run holds any branch of the task.
func (b *TaskBoard) sandboxRemoteRefusal(ctx context.Context, p *gitPlanned) error {
	if b.taskSandboxed(ctx, p.tc) {
		return errors.New("a sandboxed run cannot fetch, pull, push or clone")
	}
	return nil
}

// gateRemote refuses fetch, pull and push for a sandboxed task, and pushes of other tasks' or
// reserved branches. A force push (lease) also needs an unshared branch of this task, run from its
// own worktree.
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
	if p.cmd.Lease {
		if err := b.gateLease(ctx, p, live); err != nil {
			return err
		}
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

// sharedRow reports a row whose branch another row, or an adopted branch, also holds.
func sharedRow(live []model.AdeTaskBranch, rec model.CodeRepo, row *model.AdeTaskBranch) bool {
	return row.Adopted || countNamed(live, rec.ID, row.Name) != 1
}

// gateLease lets a force push (--force-with-lease) rewrite only the unshared, own branch of the
// task, pushed from the worktree that holds it; Bash rewrites stay local until this gate.
func (b *TaskBoard) gateLease(ctx context.Context, p *gitPlanned, live []model.AdeTaskBranch) error {
	c := p.cmd
	if p.site != siteOwn || p.row == nil || p.row.Name != c.Branch {
		return fmt.Errorf("force push runs in your own worktree of %s, with that branch checked out", c.Branch)
	}
	if p.row.Kind != model.AdeBranchKindMine {
		return fmt.Errorf("the branch %s of %s on this task is not yours to force push", p.row.Name, p.nick)
	}
	if sharedRow(live, p.rec, p.row) {
		return fmt.Errorf("branch %s is shared with another row; it is never force pushed here", p.row.Name)
	}
	if text, err := b.reservedBranchText(ctx, p.rec.ID, p.row.Name); err != nil {
		return err
	} else if text != "" {
		return fmt.Errorf("%q belongs to the repo; it is never force pushed", p.row.Name)
	}
	if g, ok := b.mergeGrantOf(p.tc.task.ID); ok && g.repoID == p.rec.ID && g.target == c.From {
		return fmt.Errorf("%s is the merge target; it is never force pushed", c.From)
	}
	if c.From != "" && c.From != c.Branch {
		return fmt.Errorf("force push of %s goes to the same branch name on the remote", c.Branch)
	}
	return nil
}

// cloneRoot is the folder that holds the task's clones; "" when the task has no local files folder.
// It sits beside the task folders, not in one: a sandboxed agent writes its task folder, and a
// clone's `.git/config` steers the git Kira runs unsandboxed.
func (b *TaskBoard) cloneRoot(taskID string) string {
	if b.deps.FilesDir == "" {
		return ""
	}
	return filepath.Join(b.deps.FilesDir, cloneDirName, pathSegment(taskID))
}

// cloneDirName is the dot folder of FilesDir that holds every task's clones; the idle watch skips
// top-level dot folders.
const cloneDirName = ".clones"

// ensureCloneRoot creates the task's clone folder so a sandbox can grant its read before the
// first clone.
func (b *TaskBoard) ensureCloneRoot(taskID string) (string, error) {
	root := b.cloneRoot(taskID)
	if root == "" {
		return "", nil
	}
	return root, fileservice.HostPrivate().MkdirAll(root)
}

// removeClones drops the task's clones; they are scratch copies, best effort.
func (b *TaskBoard) removeClones(taskID string) {
	if root := b.cloneRoot(taskID); root != "" {
		if err := fileservice.Host().RemoveAll(root); err != nil {
			slog.Warn("ade: remove task clones", "scope", "ade", "task", taskID, "err", err)
		}
	}
}

// planClone plans `git clone URL [NAME]` into the task's clones folder; the clone has no repo of
// Kira's, so it runs outside the repo lock.
func (b *TaskBoard) planClone(ctx context.Context, tc *taskCtx, call agentmcp.SpaceCall, cmd execcmd.GitCmd) (*gitPlanned, error) {
	root := b.cloneRoot(tc.task.ID)
	if host, err := b.hostOfTask(tc.task.ID); err != nil {
		return nil, err
	} else if root == "" || host != "" {
		return nil, errors.New("this task has no local folder for clones")
	}
	p := &gitPlanned{cmd: cmd, tc: tc, dir: root, site: siteClone, nick: cmd.Target, call: call}
	if err := b.sandboxRemoteRefusal(ctx, p); err != nil {
		return nil, err
	}
	dest := filepath.Join(root, cmd.Path)
	if ok, err := fileservice.Host().Exists(dest); err != nil || ok {
		return nil, fmt.Errorf("clone %s exists. Pass another NAME", cmd.Path)
	}
	if err := fileservice.HostPrivate().MkdirAll(root); err != nil {
		return nil, fmt.Errorf("create the clones folder: %w", err)
	}
	p.cmd.Argv = []string{"clone", "--", cmd.URL, dest}
	return p, nil
}

// gitBinary is the git the board runs; unavailable git is a plain error.
func (b *TaskBoard) gitBinary(ctx context.Context) (string, error) {
	status := b.deps.GitStatus(ctx)
	if status.Kind != "ok" && status.Kind != "tooOld" {
		return "", fmt.Errorf("git is unavailable: %s", status.Kind)
	}
	return status.Path, nil
}

// runLoose runs a command of a clone site: no repo entry, no repo lock, no hooks, and only the
// transports a clone URL may spell. The env allowlist beats any config in the clone.
func (b *TaskBoard) runLoose(ctx context.Context, p *gitPlanned, args, env, notes []string) (dbmcp.GitOutcome, error) {
	git, err := b.gitBinary(ctx)
	if err != nil {
		return dbmcp.GitOutcome{}, err
	}
	pre := []string{"-c", "core.hooksPath=" + hooksOff, "-c", "core.sshCommand=ssh"}
	protocols := "https:ssh"
	// A clone made over loopback http keeps that remote; fetch and pull read the URL Kira wrote.
	if p.cmd.Op != execcmd.GitClone || strings.HasPrefix(p.cmd.URL, "http://") {
		protocols += ":http"
	}
	// The ceiling stops git discovering a repo above the clones folder, such as the user's home.
	env = append(slices.Clone(env), "GIT_ALLOW_PROTOCOL="+protocols, "GIT_CEILING_DIRECTORIES="+evalDir(b.cloneRoot(p.tc.task.ID)))
	res, err := gitclient.Run(ctx, b.deps.Runner, git, gitclient.Spec{
		Dir: p.dir, Args: append(pre, args...), Env: env, Setsid: true, ReadOnly: p.cmd.Op == execcmd.GitRead, StdoutTail: gitsession.GitStdoutTail,
	})
	if err != nil {
		return dbmcp.GitOutcome{}, err
	}
	return dbmcp.GitOutcome{Stdout: string(res.Stdout), Stderr: string(res.Stderr), ExitCode: res.ExitCode, Truncated: res.StdoutTruncated, Notes: notes}, nil
}
