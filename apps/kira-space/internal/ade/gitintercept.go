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

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/ids"
)

// gitintercept.go: plain git for a task session through exec. PlanGit maps the folder to the task's own
// row, the repo's main checkout or another task's worktree and refuses what the task may not do there;
// RunGit runs the command under the repo lock, then reconciles the task's rows with what git did.

type gitSite int

const (
	siteOwn   gitSite = iota // a folder of one of this task's rows
	siteMain                 // the repo's main checkout
	siteOther                // a worktree of another task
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
}

// GitExec is the board's git for exec. TaskBoard.RunGit is the sandbox's spawn, so the seam is an adapter.
func (b *TaskBoard) GitExec() dbmcp.GitExec { return gitExec{b} }

type gitExec struct{ b *TaskBoard }

// PlanGit implements dbmcp.GitExec.
func (g gitExec) PlanGit(ctx context.Context, o dbmcp.ApprovalOrigin, argv []string) (dbmcp.GitPlan, error) {
	b := g.b
	ctx = gitOrigin(ctx, o)
	p, err := b.planGit(ctx, o, argv)
	if err != nil {
		return dbmcp.GitPlan{}, err
	}
	return dbmcp.GitPlan{Repo: p.nick, Dir: p.dir}, nil
}

// ProtectedFiles implements dbmcp.GitExec: the Kira-owned files of the task folder, the same list the sandbox denies.
func (g gitExec) ProtectedFiles(o dbmcp.ApprovalOrigin) []string {
	if g.b.deps.FilesDir == "" || o.TaskID == "" {
		return nil
	}
	return taskFolderDenyFiles(filepath.Join(g.b.deps.FilesDir, pathSegment(o.TaskID)))
}

// RunGit implements dbmcp.GitExec. It plans again under the repo lock: the first plan may be minutes old.
func (g gitExec) RunGit(ctx context.Context, o dbmcp.ApprovalOrigin, argv []string) (dbmcp.GitOutcome, error) {
	b := g.b
	ctx = gitOrigin(ctx, o)
	first, err := b.planGit(ctx, o, argv)
	if err != nil {
		return dbmcp.GitOutcome{}, err
	}
	mu := b.repoMutex(first.rec.ID)
	mu.Lock()
	p, err := b.planGit(ctx, o, argv)
	if err != nil {
		mu.Unlock()
		return dbmcp.GitOutcome{}, err
	}
	out, err := b.runPlanned(ctx, p)
	mu.Unlock()
	if err != nil {
		// A stopped fetch or push may have moved refs; reconcile is idempotent.
		if ctx.Err() != nil {
			b.reconcileAfterGit(context.WithoutCancel(ctx), p, true)
		}
		return out, err
	}
	// A read verb moves no ref, HEAD or worktree: the pass would only spend one inventory spawn per live row.
	if out.ExitCode == 0 && p.cmd.Op != execcmd.GitRead {
		out.Notes = b.reconcileAfterGit(ctx, p, false)
	}
	b.markStateDirty(p.tc.task.ID, true) // an exec call is agent activity; its effect shows in state.yaml
	return out, nil
}

// gitOrigin marks the git spawns of an exec call as ade work for the op log.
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
	// No editor can open: a merge or revert takes its default message.
	env := []string{"GIT_EDITOR=true", "GIT_MERGE_AUTOEDIT=no"}
	args := p.cmd.Argv
	if b.taskSandboxed(ctx, p.tc) {
		// A hook is repo-controlled code the sandboxed agent can write, and exec runs the command outside the sandbox.
		args = append([]string{"-c", "core.hooksPath=" + hooksOff}, args...)
	}
	res, err := entry.RunGit(ctx, p.dir, args, env, kind)
	if err != nil {
		return dbmcp.GitOutcome{}, err
	}
	return dbmcp.GitOutcome{Stdout: string(res.Stdout), Stderr: string(res.Stderr), ExitCode: res.ExitCode, Truncated: res.StdoutTruncated}, nil
}

// hooksOff is a core.hooksPath that holds no hooks.
var hooksOff = func() string {
	if runtime.GOOS == "windows" {
		return "NUL"
	}
	return "/dev/null"
}()

// taskSandboxed says a sandboxed run holds any branch of the task.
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

// gitFolder is the folder the command runs in: -C against the session folder, symlinks resolved.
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

// within reports whether dir is base or inside it.
func within(dir, base string) bool {
	if base == "" {
		return false
	}
	rel, err := filepath.Rel(evalDir(base), dir)
	return err == nil && rel != ".." && !strings.HasPrefix(rel, ".."+string(filepath.Separator))
}

// gitSite maps p.dir to a row of the task, a main checkout or another task's worktree.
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
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return err
	}
	for _, br := range live {
		if br.TaskID == p.tc.task.ID {
			continue
		}
		if rec, ok := byID[br.CodeRepoID]; ok && within(p.dir, b.ownWorktreePath(rec.Name, br)) {
			p.site, p.rec, p.nick = siteOther, rec, repoNick(p.tc, rec)
			return nil
		}
	}
	for _, rec := range recs {
		if !within(p.dir, rec.Root) {
			continue
		}
		if !slices.ContainsFunc(p.tc.branches, func(br model.AdeTaskBranch) bool { return br.CodeRepoID == rec.ID }) {
			return fmt.Errorf("repo %s is not on this task. Declare it with state repo.declare first", rec.Name)
		}
		p.site, p.rec, p.nick = siteMain, rec, repoNick(p.tc, rec)
		return nil
	}
	return fmt.Errorf("folder %s is not a registered repo or a task worktree. Run git in a folder of this task (state.yaml lists them)", p.dir)
}

func repoNick(tc *taskCtx, rec model.CodeRepo) string {
	if n := tc.nick[rec.ID]; n != "" {
		return n
	}
	return rec.Name
}

// gitGate refuses what the task may not do at the folder; reads always pass.
func (b *TaskBoard) gitGate(ctx context.Context, p *gitPlanned) error {
	c := p.cmd
	if c.Op == execcmd.GitRead {
		return nil
	}
	switch p.site {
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
	case execcmd.GitBranchDelete, execcmd.GitPushDelete:
		if c.Op == execcmd.GitPushDelete {
			if err := b.sandboxRemoteRefusal(ctx, p); err != nil {
				return err
			}
		}
		return b.gateDelete(p, live)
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

// takenText says why another live row of the repo already owns name, "" when none does.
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

// openCRRefusal refuses when branch has an open change request: the row would lose it.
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

// gateDelete refuses to delete a reserved branch or one another task's row stands on.
func (b *TaskBoard) gateDelete(p *gitPlanned, live []model.AdeTaskBranch) error {
	for _, name := range p.cmd.Names {
		if text, err := b.reservedBranchText(context.Background(), p.rec.ID, name); err != nil {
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
	if p.cmd.Op == execcmd.GitPushDelete && p.cmd.Branch != "" {
		if text, err := b.reservedBranchText(context.Background(), p.rec.ID, p.cmd.Branch); err != nil {
			return err
		} else if text != "" {
			return fmt.Errorf("%q belongs to the repo; it is never deleted", p.cmd.Branch)
		}
		if r, ok := liveRowNamed(live, p.rec.ID, p.cmd.Branch); ok && r.TaskID != p.tc.task.ID {
			return fmt.Errorf("branch %s is on task %q; it is not yours to delete", p.cmd.Branch, b.taskTitleOf(r.TaskID))
		}
	}
	return nil
}

// NextWorktreePath is a fresh folder an agent may give git worktree add for the repo.
// The path stays the same until a folder exists there, so state.yaml does not change on every write.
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

// ownFolderRow finds the task row whose own folder is path.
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

// sandboxRemoteRefusal refuses a remote command while a sandboxed run holds any branch of the task, whatever
// folder the command names.
func (b *TaskBoard) sandboxRemoteRefusal(ctx context.Context, p *gitPlanned) error {
	if b.taskSandboxed(ctx, p.tc) {
		return errors.New("a sandboxed run cannot fetch, pull or push. Use state remote.fetch or branch.push")
	}
	return nil
}

// gateRemote refuses fetch, pull and push for a sandboxed task, and a push of anything but the task's own
// branches, or to a name the repo reserves or another task owns.
func (b *TaskBoard) gateRemote(ctx context.Context, p *gitPlanned, live []model.AdeTaskBranch) error {
	if err := b.sandboxRemoteRefusal(ctx, p); err != nil {
		return err
	}
	if p.cmd.Op != execcmd.GitPush || p.cmd.Branch == "" {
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
