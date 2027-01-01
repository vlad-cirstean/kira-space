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

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// Auth git for task sessions through exec: planGit resolves where a command runs and what to
// tell the agent; runGit runs under the repo lock. Kira refuses no git action the owner did not
// configure: what a gate used to check is a note.

// The git operations the block classifies that the board treats apart.
const (
	gitOpRead       = "read"
	gitOpFetch      = "fetch"
	gitOpPull       = "pull"
	gitOpPush       = "push"
	gitOpPushDelete = "push.rm"
	gitOpClone      = "clone"
)

type gitSite int

const (
	siteOwn   gitSite = iota // a folder of one of this task's rows
	siteRepo                 // any other folder of a registered repo: main checkout, another task's worktree, the merge folder
	siteClone                // a clone of the task's clones folder; no repo of Kira's
)

type gitPlanned struct {
	cmd  door.GitCommand
	site gitSite
	dir  string
	tc   *taskCtx
	rec  model.CodeRepo
	nick string
	row  *model.AdeTaskBranch // siteOwn
	call agentmcp.SpaceCall
	// notes are facts for the agent's result: what a gate used to refuse.
	notes []string
	// declare marks a repo the task does not have yet; runGit declares it on first use.
	declare bool
}

// GitExec is the board's git for exec, over the command the block parsed.
type GitExec interface {
	// PlanGit resolves and refuses before anything runs.
	PlanGit(ctx context.Context, o door.GitOrigin, cmd door.GitCommand) (door.GitPlan, error)
	// RunGit plans again under the repo lock, runs git, then reconciles the task's rows.
	RunGit(ctx context.Context, o door.GitOrigin, cmd door.GitCommand) (door.GitOutcome, error)
	// ProtectedFiles are the task's Kira-owned paths; a redirect must not reach what the sandbox
	// denies.
	ProtectedFiles(o door.GitOrigin) []string
}

// GitExec is the board's git for exec; TaskBoard.RunGit is the sandbox's spawn, so this seam is an
// adapter.
func (b *TaskBoard) GitExec() GitExec { return gitExec{b} }

type gitExec struct{ b *TaskBoard }

func (g gitExec) PlanGit(ctx context.Context, o door.GitOrigin, cmd door.GitCommand) (door.GitPlan, error) {
	b := g.b
	ctx = gitOrigin(ctx, o)
	p, err := b.planGit(ctx, o, cmd)
	if err != nil {
		return door.GitPlan{}, err
	}
	return door.GitPlan{Repo: p.nick, Dir: p.dir}, nil
}

// ProtectedFiles implements GitExec: the task folder's Kira-owned files, as the sandbox denies.
func (g gitExec) ProtectedFiles(o door.GitOrigin) []string {
	if g.b.deps.FilesDir == "" || o.TaskID == "" {
		return nil
	}
	return taskFolderDenyFiles(filepath.Join(g.b.deps.FilesDir, pathSegment(o.TaskID)))
}

// RunGit implements GitExec.
func (g gitExec) RunGit(ctx context.Context, o door.GitOrigin, cmd door.GitCommand) (door.GitOutcome, error) {
	ctx = gitOrigin(ctx, o)
	return g.b.runGit(ctx, func() (*gitPlanned, error) { return g.b.planGit(ctx, o, cmd) })
}

// runGit runs one planned command. A read runs without the repo lock. Any other command plans
// again under it, as the first plan may be minutes old; a network command then runs after the lock
// drops, so a slow remote stalls no other task of the repo. A clone site has no repo to lock.
func (b *TaskBoard) runGit(ctx context.Context, plan func() (*gitPlanned, error)) (door.GitOutcome, error) {
	first, err := plan()
	if err != nil {
		return door.GitOutcome{}, err
	}
	var declared string
	if first.declare {
		if _, err := b.DeclareRepos(ctx, first.tc.task.ID, []string{first.rec.ID}); err != nil {
			return door.GitOutcome{}, err
		}
		declared = fmt.Sprintf(repoAddedNote, first.nick)
		if first, err = plan(); err != nil {
			return door.GitOutcome{}, err
		}
	}
	p := first
	var mu *sync.Mutex
	if first.cmd.Op != gitOpRead && first.site != siteClone {
		mu = b.repoMutex(first.rec.ID)
		mu.Lock()
		if p, err = plan(); err != nil {
			mu.Unlock()
			return door.GitOutcome{}, err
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
	if declared != "" {
		out.Notes = append([]string{declared}, out.Notes...)
	}
	if err != nil {
		if ctx.Err() != nil && p.site != siteClone {
			b.afterGit(context.WithoutCancel(ctx), p)
		}
		return out, err
	}
	if out.ExitCode == 0 && p.cmd.Op != gitOpRead && p.site != siteClone {
		out.Notes = append(out.Notes, b.afterGit(ctx, p)...)
	}
	b.markStateDirty(p.tc.task.ID, true) // a git call is agent activity; its effect shows in state.yaml
	return out, nil
}

// onNetwork reports a command that waits on a remote.
func onNetwork(op string) bool {
	switch op {
	case gitOpFetch, gitOpPull, gitOpPush, gitOpPushDelete, gitOpClone:
		return true
	}
	return false
}

func gitOrigin(ctx context.Context, o door.GitOrigin) context.Context {
	return oplog.WithOrigin(ctx, oplog.Origin{Module: oplog.ModuleADE, Trigger: oplog.TriggerMCP, Label: "MCP exec", TaskID: o.TaskID})
}

func (b *TaskBoard) runPlanned(ctx context.Context, p *gitPlanned) (door.GitOutcome, error) {
	env := []string{"GIT_EDITOR=true", "GIT_MERGE_AUTOEDIT=no"}
	args := p.cmd.Argv
	notes := slices.Clone(p.notes)
	if taskHardened(p.tc) {
		// A hook is repo-controlled code a sandboxed agent can write, and exec runs it outside the
		// sandbox.
		args = append([]string{"-c", "core.hooksPath=" + hooksOff}, args...)
		if p.cmd.Op != gitOpRead {
			notes = append(notes, hooksOffNote)
		}
	}
	// A submodule's config and hooks are agent-written, and git would run its fetch or push outside
	// the sandbox: no config default may recurse.
	args = append([]string{"-c", "submodule.recurse=false", "-c", "fetch.recurseSubmodules=false", "-c", "push.recurseSubmodules=no"}, args...)
	if p.cmd.Op == gitOpPush {
		// A bare --force-with-lease after a fetch still refuses a remote commit the agent never
		// saw.
		args = append([]string{"-c", "push.useForceIfIncludes=true"}, args...)
	}
	if p.site == siteClone {
		return b.runLoose(ctx, p, args, env, notes)
	}
	entry, err := b.openRepo(ctx, p.rec.ID)
	if err != nil {
		return door.GitOutcome{}, err
	}
	kind := gitsession.GitRunWrite
	switch p.cmd.Op {
	case gitOpRead:
		kind = gitsession.GitRunRead
	case gitOpFetch, gitOpPush, gitOpPushDelete:
		kind = gitsession.GitRunRemote
	}
	res, err := entry.RunGit(ctx, p.dir, args, env, kind)
	if err != nil {
		return door.GitOutcome{}, err
	}
	return door.GitOutcome{Stdout: string(res.Stdout), Stderr: string(res.Stderr), ExitCode: res.ExitCode, Truncated: res.StdoutTruncated, Notes: notes}, nil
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
	return taskOwner(tc.task).Hardened()
}

func (b *TaskBoard) planGit(ctx context.Context, o door.GitOrigin, cmd door.GitCommand) (*gitPlanned, error) {
	tc, err := b.spaceCtx(o.TaskID)
	if err != nil {
		return nil, err
	}
	call := agentmcp.SpaceCall{TaskID: o.TaskID, RunID: o.RunID, StepID: o.StepID, SessionID: o.SessionID}
	if cmd.Op == gitOpClone {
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
	if err := b.gitRemoteConfigured(ctx, p); err != nil {
		return nil, err
	}
	if err := b.gitPrepare(ctx, p); err != nil {
		return nil, err
	}
	return p, nil
}

// gitRemoteConfigured refuses a remote operand that is no configured remote of the repo: git reads
// any other name as a URL, so a relative path would select the local transport and run the target's
// hooks outside the sandbox.
func (b *TaskBoard) gitRemoteConfigured(ctx context.Context, p *gitPlanned) error {
	if p.site == siteClone || p.cmd.Remote == "" {
		return nil
	}
	entry, err := b.openRepo(ctx, p.rec.ID)
	if err != nil {
		return err
	}
	remotes, err := entry.Remotes(ctx)
	if err != nil {
		return err
	}
	if !slices.Contains(remotes, p.cmd.Remote) {
		return fmt.Errorf("exec refused: %q is not a configured remote of %s (configured: %s). Nothing ran", p.cmd.Remote, p.nick, strings.Join(remotes, ", "))
	}
	return nil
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
				p.dir = evalDir(path)
				p.site, p.row, p.rec = siteOwn, &p.tc.branches[i], byID[br.CodeRepoID]
				p.nick = repoNick(p.tc, p.rec)
				return nil
			}
		}
	}
	if found, err := b.gitSiteForeign(p, byID); found || err != nil {
		return err
	}
	if rec, root, ok := b.repoRootOfDir(ctx, p.dir, recs); ok {
		p.dir = root
		return b.setRepoSite(p, rec)
	}
	return fmt.Errorf("folder %s is not a registered repo or a clone. exec git runs in a registered repo or your clones, run git in Bash here", p.dir)
}

// setRepoSite makes p a command in a folder of rec that is no row of this task.
func (b *TaskBoard) setRepoSite(p *gitPlanned, rec model.CodeRepo) error {
	p.declare = !slices.ContainsFunc(p.tc.branches, func(br model.AdeTaskBranch) bool { return br.CodeRepoID == rec.ID })
	p.site, p.rec, p.nick = siteRepo, rec, repoNick(p.tc, rec)
	return nil
}

// repoOfDir is the registered repo holding dir: its root, else one of its worktrees wherever that
// lives.
func (b *TaskBoard) repoOfDir(ctx context.Context, dir string, recs []model.CodeRepo) (model.CodeRepo, bool) {
	rec, _, ok := b.repoRootOfDir(ctx, dir, recs)
	return rec, ok
}

// repoRootOfDir is repoOfDir plus the root folder that matched. exec git runs there, never in dir:
// a nested repo the agent created below the root would give git a config the agent controls.
func (b *TaskBoard) repoRootOfDir(ctx context.Context, dir string, recs []model.CodeRepo) (model.CodeRepo, string, bool) {
	// The deepest of the repo's root and its worktrees holding dir wins: a worktree below the root
	// is its own checkout.
	best := func(rec model.CodeRepo, root string) (model.CodeRepo, string, bool) {
		if entry, err := b.openRepo(ctx, rec.ID); err == nil {
			if list, err := entry.Worktrees(ctx); err == nil {
				for _, w := range list {
					if within(dir, w.Path) && len(evalDir(w.Path)) > len(root) {
						root = evalDir(w.Path)
					}
				}
			}
		}
		return rec, root, true
	}
	// The deepest match across repos wins: a repo registered inside another owns its own folder.
	var found model.CodeRepo
	var foundRoot string
	for _, rec := range recs {
		root := ""
		if within(dir, rec.Root) {
			root = evalDir(rec.Root)
		} else if !b.repoHeld(rec.ID) {
			// Listing worktrees spawns git and opens the repo: do it for a folder outside the root
			// only when the board already holds the repo.
			continue
		}
		if r, rt, _ := best(rec, root); rt != "" && len(rt) > len(foundRoot) {
			found, foundRoot = r, rt
		}
	}
	if foundRoot != "" {
		return found, foundRoot, true
	}
	return model.CodeRepo{}, "", false
}

// repoHeld reports whether the board has an open entry for the repo.
func (b *TaskBoard) repoHeld(codeRepoID string) bool {
	b.mu.Lock()
	gitID, known := b.gitRepoIDOf[codeRepoID]
	b.mu.Unlock()
	if !known {
		return false
	}
	_, ok := b.conn.Entry(gitID)
	return ok
}

// gitSiteForeign sets the site when the folder is another task's worktree.
func (b *TaskBoard) gitSiteForeign(p *gitPlanned, byID map[string]model.CodeRepo) (bool, error) {
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return false, err
	}
	for _, br := range live {
		if br.TaskID == p.tc.task.ID {
			continue
		}
		if rec, ok := byID[br.CodeRepoID]; ok && within(p.dir, b.ownWorktreePath(rec.Name, br)) {
			p.dir = evalDir(b.ownWorktreePath(rec.Name, br))
			p.site, p.rec, p.nick = siteRepo, rec, repoNick(p.tc, rec)
			return true, nil
		}
	}
	return false, nil
}

func repoNick(tc *taskCtx, rec model.CodeRepo) string {
	if n := tc.nick[rec.ID]; n != "" {
		return n
	}
	return rec.Name
}

// gitPrepare collects the notes; it refuses nothing.
func (b *TaskBoard) gitPrepare(ctx context.Context, p *gitPlanned) error {
	c := p.cmd
	if p.site == siteClone || c.Op == gitOpRead {
		return nil
	}
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return err
	}
	p.notes = b.gitNotes(ctx, p, live)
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

func countNamed(live []model.AdeTaskBranch, codeRepoID, name string) int {
	n := 0
	for _, r := range live {
		if r.CodeRepoID == codeRepoID && r.Name == name {
			n++
		}
	}
	return n
}

// gitNotes are the facts a gate used to refuse on, one line each: the agent may still be right to
// go on. A failed lookup drops its note and never fails the call.
func (b *TaskBoard) gitNotes(ctx context.Context, p *gitPlanned, live []model.AdeTaskBranch) []string {
	var notes []string
	add := func(s string) {
		if s != "" && !slices.Contains(notes, s) {
			notes = append(notes, s)
		}
	}
	names := gitNoteTargets(p, live, add)
	for _, name := range names {
		if name != "" {
			b.branchNameNotes(ctx, p, live, name, add)
		}
	}
	return notes
}

// gitNoteTargets are the branch names a command touches.
func gitNoteTargets(p *gitPlanned, live []model.AdeTaskBranch, add func(string)) (names []string) {
	c := p.cmd
	switch c.Op {
	case gitOpPush:
		names = []string{c.Branch, c.From}
		if c.PlusRef {
			add("note: +refspec force-updates the remote branch")
		}
		if c.Lease && p.row != nil && p.row.Name == c.Branch && (p.row.Adopted || countNamed(live, p.rec.ID, c.Branch) != 1) {
			add(fmt.Sprintf("note: branch %s is on several rows", c.Branch))
		}
	case gitOpPushDelete:
		names = []string{c.Branch}
	}
	return names
}

// branchNameNotes are the facts about one branch name a command touches.
func (b *TaskBoard) branchNameNotes(ctx context.Context, p *gitPlanned, live []model.AdeTaskBranch, name string, add func(string)) {
	kind, err := b.reservedBranch(ctx, p.rec.ID, name)
	if err != nil {
		slog.Debug("ade: reserved branch note", "scope", "ade", "err", err)
	}
	switch kind {
	case reservedMain:
		add(fmt.Sprintf("note: %s is the repo's main branch", name))
	case reservedIntegration:
		add(fmt.Sprintf("note: %s is an integration branch of the repo", name))
	}
	if other, ok := liveRowNamed(live, p.rec.ID, name); ok && other.TaskID != p.tc.task.ID {
		add(fmt.Sprintf("note: branch %s is also on task %q", name, b.taskTitleOf(other.TaskID)))
	}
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
func (b *TaskBoard) planClone(ctx context.Context, tc *taskCtx, call agentmcp.SpaceCall, cmd door.GitCommand) (*gitPlanned, error) {
	root := b.cloneRoot(tc.task.ID)
	if host, err := b.hostOfTask(tc.task.ID); err != nil {
		return nil, err
	} else if root == "" || host != "" {
		return nil, errors.New("this task has no local folder for clones")
	}
	p := &gitPlanned{cmd: cmd, tc: tc, dir: root, site: siteClone, nick: cmd.Target, call: call}
	dest := filepath.Join(root, cmd.Path)
	if ok, err := fileservice.Host().Exists(dest); err != nil || ok {
		return nil, fmt.Errorf("clone %s exists. Pass another NAME", cmd.Path)
	}
	if err := fileservice.HostPrivate().MkdirAll(root); err != nil {
		return nil, fmt.Errorf("create the clones folder: %w", err)
	}
	p.cmd.Argv = slices.Concat([]string{"clone"}, cmd.Flags, []string{"--", cmd.URL, dest})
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
func (b *TaskBoard) runLoose(ctx context.Context, p *gitPlanned, args, env, notes []string) (door.GitOutcome, error) {
	git, err := b.gitBinary(ctx)
	if err != nil {
		return door.GitOutcome{}, err
	}
	pre := []string{"-c", "core.hooksPath=" + hooksOff, "-c", "core.sshCommand=ssh"}
	protocols := "https:ssh"
	// A clone made over loopback http keeps that remote; fetch and pull read the URL Kira wrote.
	if p.cmd.Op != gitOpClone || strings.HasPrefix(p.cmd.URL, "http://") {
		protocols += ":http"
	}
	// The ceiling stops git discovering a repo above the clones folder, such as the user's home.
	env = append(slices.Clone(env), "GIT_ALLOW_PROTOCOL="+protocols, "GIT_CEILING_DIRECTORIES="+evalDir(b.cloneRoot(p.tc.task.ID)))
	res, err := gitclient.Run(ctx, b.deps.Runner, git, gitclient.Spec{
		Dir: p.dir, Args: append(pre, args...), Env: env, Setsid: true, ReadOnly: p.cmd.Op == gitOpRead, StdoutTail: gitsession.GitStdoutTail,
	})
	if err != nil {
		return door.GitOutcome{}, err
	}
	return door.GitOutcome{Stdout: string(res.Stdout), Stderr: string(res.Stderr), ExitCode: res.ExitCode, Truncated: res.StdoutTruncated, Notes: notes}, nil
}
