package ade

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"os"
	"path/filepath"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitprepare"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/runoutcome"
	"github.com/kirathecat/kira-studio/internal/secrets"
)

// Creates the worktrees a run needs and runs each repo's prepare script in a new one; the
// setupReady gate holds runs until it finishes.

const maxBranchSlug = 40

func slug(s string) string {
	var sb strings.Builder
	dash := true
	for _, r := range strings.ToLower(s) {
		if (r >= 'a' && r <= 'z') || (r >= '0' && r <= '9') {
			sb.WriteRune(r)
			dash = false
		} else if !dash {
			sb.WriteByte('-')
			dash = true
		}
	}
	out := strings.Trim(sb.String(), "-")
	if len(out) > maxBranchSlug {
		out = strings.Trim(out[:maxBranchSlug], "-")
	}
	if out == "" {
		return "task"
	}
	return out
}

func pathSegment(s string) string {
	s = strings.NewReplacer("/", "-", "\\", "-", "\x00", "").Replace(s)
	if s == "" || s == "." || s == ".." {
		return "repo"
	}
	return s
}

// taskTitle mirrors labels.ts taskTitle.
func taskTitle(t model.AdeTask, branches []model.AdeTaskBranch) string {
	switch {
	case t.Title != "":
		return t.Title
	case t.JiraKey != "":
		return t.JiraKey
	}
	for _, br := range branches {
		if br.Name != "" {
			return br.Name
		}
	}
	return "New task"
}

func localBranch(inv []porcelain.InventoryRef, short string) (porcelain.InventoryRef, bool) {
	for _, r := range inv {
		if r.Remote == "" && r.Short == short {
			return r, true
		}
	}
	return porcelain.InventoryRef{}, false
}

func remoteBranch(inv []porcelain.InventoryRef, short string) (porcelain.InventoryRef, bool) {
	var found porcelain.InventoryRef
	ok := false
	for _, r := range inv {
		if r.Remote != "" && r.Short == short && (!ok || r.Remote == "origin") {
			found, ok = r, true
		}
	}
	return found, ok
}

func branchExists(inv []porcelain.InventoryRef, short string) bool {
	for _, r := range inv {
		if r.Short == short {
			return true
		}
	}
	return false
}

type worktreeResult struct {
	Path  string
	Name  string
	Fresh bool
}

// ensureWorktree makes the branch's worktree exist: a checked-out branch runs there, a created one
// gets an existingBranch worktree, else a newBranch from its base.
func (b *TaskBoard) ensureWorktree(ctx context.Context, rec model.CodeRepo, sb model.AdeTaskBranch, naming newBranchName) (res worktreeResult, err error) {
	if err := b.checkNotArchiving(sb.TaskID); err != nil {
		return worktreeResult{}, err
	}
	end := b.beginWorktreeOp(sb.ID, wtCreating)
	defer func() { end(err) }()
	// A host seed streams the repo for minutes: it takes the repo lock only for its git parts.
	if host, err := b.hostOfTask(sb.TaskID); err != nil {
		return worktreeResult{}, err
	} else if host != "" {
		return b.hostWorktree(ctx, host, rec, sb, naming)
	}
	mu := b.repoMutex(sb.CodeRepoID)
	mu.Lock()
	defer mu.Unlock()
	// Creates run outside the task lock: the row may have been named, detached or archived since
	// the caller read it.
	cur, err := b.deps.Tasks.GetBranch(sb.ID)
	if err != nil {
		return worktreeResult{}, err
	}
	if cur.ArchivedAt != nil {
		return worktreeResult{}, invalid("branch %s is no longer on the task", cmpNonEmpty(cur.Name, sb.ID))
	}
	if sb.Name == "" {
		sb.Name = cur.Name
	}
	if sb.WorktreeDir == "" {
		sb.WorktreeDir = cur.WorktreeDir
	}
	entry, err := b.openRepo(ctx, sb.CodeRepoID)
	if err != nil {
		return worktreeResult{}, err
	}
	inv, err := entry.BranchInventory(ctx)
	if err != nil {
		return worktreeResult{}, err
	}
	if sb.Name != "" {
		cache := b.newAttachCache()
		cache.seed(sb.CodeRepoID, inv)
		return b.namedWorktree(ctx, entry, rec, sb, inv, cache)
	}
	return b.newBranchWorktree(ctx, entry, rec, sb, naming, inv)
}

func (b *TaskBoard) namedWorktree(ctx context.Context, entry *gitsession.RepoEntry, rec model.CodeRepo, sb model.AdeTaskBranch, inv []porcelain.InventoryRef, cache *attachCache) (worktreeResult, error) {
	at, err := cache.worktree(ctx, sb)
	if err != nil {
		return worktreeResult{}, err
	}
	if at.attached != "" {
		return worktreeResult{Path: at.attached, Name: sb.Name}, nil
	}
	if at.owner != nil {
		return worktreeResult{}, invalid("branch %s is checked out in the worktree of another task (%s). Free it first (git switch to another branch there), or pick another branch.", sb.Name, at.holder)
	}
	if at.detached && at.holder == "" && b.registeredWorktree(ctx, entry, at.own) {
		// The row's own folder was detached for another task; the branch is free again.
		var err error
		if rb, ok := remoteBranch(inv, sb.Name); ok && !hasLocal(inv, sb.Name) {
			// A review folder turned into the user's own: the branch exists only on the remote.
			err = entry.SwitchWorktreeTracking(ctx, at.own, sb.Name, rb.Remote+"/"+rb.Short)
		} else {
			err = entry.SwitchWorktree(ctx, at.own, sb.Name)
		}
		if err != nil {
			return worktreeResult{}, err
		}
		return worktreeResult{Path: at.own, Name: sb.Name}, nil
	}
	path, err := b.worktreeDirFor(sb, rec.Name, "")
	if err != nil {
		return worktreeResult{}, err
	}
	if sb.Kind == model.AdeBranchKindReview {
		// Someone else's work: detached, so no local branch is made and a checkout elsewhere
		// never blocks it.
		req := gitsession.OpRequest{Kind: "worktreeAdd", Mode: "detach", Path: path, Branch: sb.Name, StartPoint: sb.Name}
		if _, local := localBranch(inv, sb.Name); !local {
			if rb, ok := remoteBranch(inv, sb.Name); ok {
				req.StartPoint = rb.Remote + "/" + rb.Short
			}
		}
		if err := b.addWorktree(ctx, entry, req); err != nil {
			return worktreeResult{}, err
		}
		return worktreeResult{Path: path, Name: sb.Name, Fresh: true}, nil
	}
	req := gitsession.OpRequest{Kind: "worktreeAdd", Mode: "existingBranch", Path: path, Branch: sb.Name}
	if _, local := localBranch(inv, sb.Name); !local {
		// Remote-only: git cannot resolve the bare short name, so branch off the tracking ref.
		if rb, ok := remoteBranch(inv, sb.Name); ok {
			req.Mode, req.StartPoint = "newBranch", rb.Remote+"/"+rb.Short
		}
	}
	if err := b.addWorktree(ctx, entry, req); err != nil {
		return worktreeResult{}, err
	}
	return worktreeResult{Path: path, Name: sb.Name, Fresh: true}, nil
}

func hasLocal(inv []porcelain.InventoryRef, name string) bool {
	_, ok := localBranch(inv, name)
	return ok
}

func (b *TaskBoard) newBranchWorktree(ctx context.Context, entry *gitsession.RepoEntry, rec model.CodeRepo, sb model.AdeTaskBranch, naming newBranchName, inv []porcelain.InventoryRef) (worktreeResult, error) {
	start, err := b.startPoint(ctx, entry, sb)
	if err != nil {
		return worktreeResult{}, err
	}
	name, err := b.claimBranchName(sb, naming, inv)
	if err != nil {
		return worktreeResult{}, err
	}
	path, err := b.worktreeDirFor(sb, rec.Name, "")
	if err == nil {
		req := gitsession.OpRequest{Kind: "worktreeAdd", Mode: "newBranch", Path: path, Branch: name, StartPoint: start}
		err = b.addWorktree(ctx, entry, req)
	}
	if err != nil {
		if rerr := b.deps.Tasks.SetBranchName(sb.ID, ""); rerr != nil {
			slog.Warn("ade: release branch name", "scope", "ade", "branch", sb.ID, "err", rerr)
		}
		return worktreeResult{}, err
	}
	return worktreeResult{Path: path, Name: name, Fresh: true}, nil
}

func (b *TaskBoard) registeredWorktree(ctx context.Context, entry *gitsession.RepoEntry, path string) bool {
	list, err := entry.Worktrees(ctx)
	if err != nil {
		return false
	}
	for _, w := range list {
		if filepath.Clean(w.Path) == filepath.Clean(path) {
			return true
		}
	}
	return false
}

type newBranchName struct{ title, wanted string }

// claimBranchName stores the branch's name before git runs; an explicit existing name is refused, a
// derived one gets -2, -3.
func (b *TaskBoard) claimBranchName(sb model.AdeTaskBranch, n newBranchName, inv []porcelain.InventoryRef) (string, error) {
	if n.wanted != "" {
		if branchExists(inv, n.wanted) {
			return "", invalid("branch %s already exists", n.wanted)
		}
		if err := b.deps.Tasks.SetBranchName(sb.ID, n.wanted); err != nil {
			return "", branchNameErr(err, n.wanted)
		}
		return n.wanted, nil
	}
	base := "feat/" + slug(n.title)
	for i := 1; ; i++ {
		name := base
		if i > 1 {
			name = fmt.Sprintf("%s-%d", base, i)
		}
		if branchExists(inv, name) {
			continue
		}
		err := b.deps.Tasks.SetBranchName(sb.ID, name)
		if err == nil {
			return name, nil
		}
		if !errors.Is(err, repos.ErrBranchNameTaken) {
			return "", err
		}
	}
}

func branchNameErr(err error, name string) error {
	if errors.Is(err, repos.ErrBranchNameTaken) {
		return invalid("branch %s is already on a task", name)
	}
	return err
}

// newBranchBase resolves where a new branch starts: full is the git ref, display the user-facing
// name; a missing base returns refusal text.
func (b *TaskBoard) newBranchBase(ctx context.Context, entry *gitsession.RepoEntry, sb model.AdeTaskBranch) (full, display, refusal string, err error) {
	sc, err := b.baseCtxFor(ctx, entry, sb.CodeRepoID)
	if err != nil {
		return "", "", "", err
	}
	br := sc.resolveBase(sb)
	switch br.reason {
	case baseParentDraft:
		return "", "", fmt.Sprintf("base %s is not created yet: start its task first", cmpNonEmpty(sc.byID[sb.BaseBranchID].Name, "branch")), nil
	case baseMissing:
		return "", "", fmt.Sprintf("base %s no longer exists", br.name), nil
	}
	if !br.ok {
		return "", "", "", nil
	}
	if br.name != sc.mainName {
		display = br.name
	}
	return br.full, display, "", nil
}

// startPoint is the ref a new branch starts from: its resolved base (remote-first), else main; a
// missing base refuses.
func (b *TaskBoard) startPoint(ctx context.Context, entry *gitsession.RepoEntry, sb model.AdeTaskBranch) (string, error) {
	full, _, refusal, err := b.newBranchBase(ctx, entry, sb)
	if err != nil {
		return "", err
	}
	if refusal != "" {
		return "", invalid("%s", refusal)
	}
	return full, nil
}

func (b *TaskBoard) addWorktree(ctx context.Context, entry *gitsession.RepoEntry, req gitsession.OpRequest) error {
	res, err := entry.RunOp(ctx, b.conn.ID, boardConnLabel, req)
	if err != nil {
		return err
	}
	if !res.OK {
		msg := "git refused"
		if res.Error != nil {
			msg = res.Error.Message
		}
		return invalid("worktree for %s: %s", req.Branch, msg)
	}
	return nil
}

// worktreeOf is where the row's branch is checked out for it; "" when nowhere or another task's
// worktree holds it.
func (b *TaskBoard) worktreeOf(ctx context.Context, sb model.AdeTaskBranch) (string, error) {
	return b.worktreeIn(ctx, b.newAttachCache(), sb)
}

// worktreeIn is worktreeOf over a shared cache: one inventory per repo for a loop of rows.
func (b *TaskBoard) worktreeIn(ctx context.Context, cache *attachCache, sb model.AdeTaskBranch) (string, error) {
	if host, err := b.hostOfTask(sb.TaskID); err != nil {
		return "", err
	} else if host != "" {
		return b.hostWorktreeOf(sb), nil
	}
	at, err := cache.worktree(ctx, sb)
	return at.attached, err
}

// startSetup records the setup and runs the repo's prepare script in the background.
func (b *TaskBoard) startSetup(rec model.CodeRepo, sb model.AdeTaskBranch, name, path string) error {
	if err := b.checkNotArchiving(sb.TaskID); err != nil {
		return err
	}
	settings, err := b.deps.GitRepoSettings(rec.RepoID)
	if err != nil {
		return err
	}
	ref := settings.WorktreePrepareRun
	if settings.WorktreePrepareScript == "" && ref == nil {
		if err := b.resetSetupLog(sb); err != nil {
			return err
		}
		now := b.deps.Now().UnixMilli()
		sink := b.newLogSink(repos.AdeLogSetup, sb.ID, sb.TaskID)
		zero := 0
		sink.add(logEvent, "no prepare script configured")
		sink.flush()
		defer b.notifyBoard()
		return b.deps.Tasks.UpsertSetup(model.AdeWorktreeSetup{BranchID: sb.ID, State: model.AdeSetupReady, StartedAt: now, FinishedAt: &now, ExitCode: &zero})
	}
	// Claim before the log reset: a busy retry must not wipe a running setup's log.
	sctx, endSetup, ok := b.claimSetup(sb.ID)
	if !ok {
		return invalid("a setup is already running for this branch")
	}
	script := setupScript{command: settings.WorktreePrepareScript, dir: path, label: settings.WorktreePrepareScript}
	if ref != nil {
		if herr := b.refuseOnHost(sb.TaskID, "A prepare script that runs a Run script"); herr != nil {
			endSetup()
			b.recordSetupFailure(sb, trimInvalid(herr))
			return nil
		}
		var err error
		if script, err = b.refSetupScript(sb, path, ref); err != nil {
			endSetup()
			b.recordSetupFailure(sb, err.Error())
			return nil
		}
	}
	if err := b.resetSetupLog(sb); err != nil {
		endSetup()
		return err
	}
	if !b.track() {
		endSetup()
		return errBoardClosed
	}
	now := b.deps.Now().UnixMilli()
	sink := b.newLogSink(repos.AdeLogSetup, sb.ID, sb.TaskID)
	if err := b.deps.Tasks.UpsertSetup(model.AdeWorktreeSetup{BranchID: sb.ID, State: model.AdeSetupRunning, StartedAt: now}); err != nil {
		endSetup()
		b.untrack()
		return err
	}
	b.notifyBoard()
	timeout, timeoutText := gitsession.ParsePrepareTimeout(settings.WorktreePrepareTimeout)
	go func() {
		defer b.untrack()
		defer endSetup()
		b.runSetup(sctx, rec, sb, name, path, script, timeout, timeoutText, sink, now)
	}()
	return nil
}

func (b *TaskBoard) claimSetup(branchID string) (context.Context, func(), bool) {
	b.runMu.Lock()
	defer b.runMu.Unlock()
	if _, busy := b.setupLive[branchID]; busy {
		return nil, nil, false
	}
	ctx, end := b.beginLiveLocked(b.setupLive, branchID)
	return ctx, end, true
}

// setupScript is what a setup runs: shell text, folder, extra env and the secret mask.
type setupScript struct {
	command, dir, label, ref string
	env                      []string
	mask                     *secrets.Masker
	// secretVals are the values mask hides, sealed when the script runs on the runner.
	secretVals []string
}

// refSetupScript resolves the Run script a repo file names as the prepare hook.
func (b *TaskBoard) refSetupScript(sb model.AdeTaskBranch, path string, ref *model.ScriptRef) (setupScript, error) {
	fail := func(reason string) (setupScript, error) {
		return setupScript{}, fmt.Errorf("Run script %q: %s", ref.Script, reason)
	}
	tc, err := b.loadTaskCtx(sb.TaskID)
	if err != nil {
		return fail(err.Error())
	}
	all, err := b.listScripts()
	if err != nil {
		return fail(err.Error())
	}
	res, err := b.resolveScriptRef(all, repoFileUse, ref.Script, ref.Values(), b.adeVars(tc, sb, path), path)
	if err != nil {
		return fail(err.Error())
	}
	return setupScript{command: res.script.Command, dir: res.dir, label: res.script.Command, env: res.env, mask: secrets.NewMasker(res.secrets...), secretVals: res.secrets, ref: ref.Script}, nil
}

func (b *TaskBoard) runSetup(ctx context.Context, rec model.CodeRepo, sb model.AdeTaskBranch, name, path string, script setupScript, timeout time.Duration, timeoutText string, sink *logSink, startedAt int64) {
	if script.mask != nil {
		sink.setMask(script.mask)
	}
	if script.ref != "" {
		sink.add(logEvent, fmt.Sprintf("running Run script %q", script.ref))
	}
	op := b.startSessionOp(ctx, opSetup, sb.TaskID, "", script.label)
	op.SetCancel(func() bool { return b.cancelLive(b.setupLive, sb.ID, errStopped) != nil })
	commonDir := rec.Root
	if entry, err := b.openRepo(ctx, sb.CodeRepoID); err == nil {
		commonDir = entry.Summary.CommonDir
	}
	shell, login := loginshell.ResolveShell(os.Getenv, loginshell.IsExecutableFile)
	runner, baseEnv, vars := b.scriptRunner(), os.Environ(), gitprepare.Vars{WorktreePath: path, WorktreeBranch: name, RepoRoot: rec.Root, RepoCommonDir: commonDir}
	hostRunner, herr := b.setupHostRunner(ctx, sb)
	if hostRunner != nil {
		// The script runs in the host: its own shell and environment, the host worktree as repo.
		runner, baseEnv, vars.RepoRoot, vars.RepoCommonDir = hostRunner, nil, path, path
	} else if local, ok := b.setupRunner(ctx, sb, script, sink); ok {
		runner = local
	}
	run := func() (gitprepare.Result, error) {
		if herr != nil {
			return gitprepare.Result{}, herr
		}
		return runner.Run(ctx, gitprepare.Spec{
			Shell: shell, LoginShell: login, Script: script.command, Dir: script.dir, Timeout: timeout,
			Env: append(gitprepare.BuildEnv(baseEnv, vars), script.env...),
			OnBatch: func(lines []gitprepare.Line) {
				for _, l := range lines {
					sink.add(l.Stream, l.Text)
				}
			},
		})
	}
	res, err := run()
	b.settleSetup(ctx, sb, res, err, timeoutText, sink, op, startedAt)
}

// settleSetup records how a setup ended and starts what waited on it. An app quit leaves the row
// running: the next start adopts a runner setup or fails it (R18).
func (b *TaskBoard) settleSetup(ctx context.Context, sb model.AdeTaskBranch, res gitprepare.Result, err error, timeoutText string, sink *logSink, op *oplog.Op, startedAt int64) {
	state, exit, note := model.AdeSetupReady, res.ExitCode, ""
	fail := func(text string) {
		state, note = model.AdeSetupFailed, text
		sink.add(logEvent, text)
	}
	if errors.Is(err, harness.ErrDetached) && b.ctx.Err() == nil {
		// The runner link closed under a live app: its host was stopped, so the child is gone.
		err = errHostStopped
	}
	switch {
	case errors.Is(err, harness.ErrDetached), res.Cancelled && err == nil && b.ctx.Err() != nil:
		sink.flush()
		op.Finish(oplog.StatusCancelled, "")
		return
	case res.Cancelled && err == nil:
		fail("cancelled: " + context.Cause(ctx).Error())
	case err != nil:
		fail(runoutcome.ForProcess(runoutcome.Process{End: runoutcome.EndStartErr, Err: err}).Reason)
	case res.TimedOut:
		fail(runoutcome.ForProcess(runoutcome.Process{End: runoutcome.EndTimeout, Timeout: timeoutText}).Reason)
	case res.ExitCode != 0:
		fail(runoutcome.ForProcess(runoutcome.Process{ExitCode: res.ExitCode}).Reason)
	}
	b.dropSetupMask(sb.ID)
	sink.flush()
	switch {
	case res.Cancelled:
		op.Finish(oplog.StatusCancelled, "")
	case state == model.AdeSetupFailed:
		op.Finish(oplog.StatusError, note)
	default:
		op.Finish(oplog.StatusOK, "")
	}
	finished := b.deps.Now().UnixMilli()
	row := model.AdeWorktreeSetup{BranchID: sb.ID, State: state, StartedAt: startedAt, FinishedAt: &finished, ExitCode: &exit, Note: note}
	if err := b.deps.Tasks.UpsertSetup(row); err != nil {
		slog.Warn("ade: record setup", "scope", "ade", "branch", sb.ID, "err", err)
		return
	}
	b.notifyBoard()
}

// recordSetupFailure stores a setup that failed before the script ran, so the card and panel show
// why.
func (b *TaskBoard) recordSetupFailure(sb model.AdeTaskBranch, note string) {
	if err := b.resetSetupLog(sb); err != nil {
		slog.Warn("ade: reset setup log", "scope", "ade", "branch", sb.ID, "err", err)
	}
	sink := b.newLogSink(repos.AdeLogSetup, sb.ID, sb.TaskID)
	sink.add(logEvent, note)
	sink.flush()
	now := b.deps.Now().UnixMilli()
	if err := b.deps.Tasks.UpsertSetup(model.AdeWorktreeSetup{BranchID: sb.ID, State: model.AdeSetupFailed, StartedAt: now, FinishedAt: &now, Note: note}); err != nil {
		slog.Warn("ade: record setup failure", "scope", "ade", "branch", sb.ID, "err", err)
		return
	}
	b.notifyBoard()
}

// resetSetupLog clears the branch's setup log for a new setup. A host task's seed has just written
// its steps there, so the one setup that follows it keeps them.
func (b *TaskBoard) resetSetupLog(sb model.AdeTaskBranch) error {
	if _, seeded := b.seededLogs.LoadAndDelete(sb.ID); seeded {
		return nil
	}
	return b.deps.Logs.Reset(repos.AdeLogSetup, sb.ID, sb.TaskID)
}
