package ade

import (
	"context"
	"encoding/json"
	"errors"
	"fmt"
	"log/slog"
	"slices"
	"sort"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/ids"
	"github.com/kirathecat/kira-studio/internal/llmprompts"
	"github.com/kirathecat/kira-studio/internal/runoutcome"
)

// A rebase is a run (purpose 'rebase') a headless Claude carries out in the branch worktrees; git
// then checks it.

const (
	rebaseStepID      = "rebase"
	noteWaitingRebase = "waiting for rebase"
	verifyTimeout     = 2 * time.Minute
)

const defaultRebaseTimeout = 20 * time.Minute

// rebaseBuiltins are a rebase run's only built-ins: no Bash; git goes through the validated git
// tool.
var rebaseBuiltins = []string{"Read", "Edit", "Write", "Grep", "Glob"}

func rebaseTools(p harness.MCPHost) []string {
	out := slices.Clone(rebaseBuiltins)
	return append(out, harness.ToolNames(p, agentmcp.Git, agentmcp.FinishStep)...)
}

func rebaseWorktrees(spec model.AdeRebaseSpec) []string {
	out := make([]string, 0, len(spec.Stack))
	for _, st := range spec.Stack {
		if st.Worktree != "" {
			out = append(out, st.Worktree)
		}
	}
	return out
}

func (b *TaskBoard) rebaseTimeout() time.Duration {
	if b.deps.RebaseTimeout > 0 {
		return b.deps.RebaseTimeout
	}
	return defaultRebaseTimeout
}

func (b *TaskBoard) rebaseDef(agent harness.Provider) stepDef {
	return stepDef{ID: rebaseStepID, Name: "Rebase", AllowedTools: rebaseTools(agent), DisallowedTools: []string{"Bash"}, Timeout: formatTimeout(b.rebaseTimeout())}
}

func formatTimeout(d time.Duration) string {
	switch {
	case d%time.Hour == 0:
		return fmt.Sprintf("%dh", d/time.Hour)
	case d%time.Minute == 0:
		return fmt.Sprintf("%dm", d/time.Minute)
	}
	return d.String()
}

func specOf(run model.AdeRun) (model.AdeRebaseSpec, error) {
	var spec model.AdeRebaseSpec
	if err := json.Unmarshal([]byte(run.SpecJSON), &spec); err != nil {
		return spec, fmt.Errorf("rebase run %s has no readable spec: %w", run.ID, err)
	}
	return spec, nil
}

// stackNode is one branch of a rebase; parent is the index of its base branch, -1 for the root.
type stackNode struct {
	sb     model.AdeTaskBranch
	parent int
}

// stackParent is the live branch br is built on: planner base, else queued-after, else its base
// name.
func stackParent(sc *boardCtx, br model.AdeTaskBranch) string {
	if p, ok := sc.byID[br.BaseBranchID]; ok && p.ID != br.ID {
		return p.ID
	}
	if p, ok := sc.byID[br.QueuedAfter]; ok && p.ID != br.ID {
		return p.ID
	}
	if p, ok := sc.byName[br.Base]; ok && br.Base != "" && p.ID != br.ID {
		return p.ID
	}
	return ""
}

func rebaseStack(sc *boardCtx, root model.AdeTaskBranch) []stackNode {
	kids := map[string][]model.AdeTaskBranch{}
	for _, br := range sc.byID {
		if br.Kind != model.AdeBranchKindMine || br.Name == "" || recordedMerge(sc, br) || br.ID == root.ID {
			continue
		}
		if p := stackParent(sc, br); p != "" {
			kids[p] = append(kids[p], br)
		}
	}
	for _, list := range kids {
		sort.Slice(list, func(i, j int) bool { return list[i].Name < list[j].Name })
	}
	out := []stackNode{{sb: root, parent: -1}}
	seen := map[string]bool{root.ID: true}
	var walk func(at int)
	walk = func(at int) {
		for _, kid := range kids[out[at].sb.ID] {
			if seen[kid.ID] {
				continue
			}
			seen[kid.ID] = true
			out = append(out, stackNode{sb: kid, parent: at})
			walk(len(out) - 1)
		}
	}
	walk(0)
	return out
}

type rebasePlan struct {
	tc        *taskCtx
	root      model.AdeTaskBranch
	sc        *boardCtx
	nick      string
	spec      model.AdeRebaseSpec
	blockers  []adewire.RebaseBlocker
	noOp      bool
	resolved  bool
	target    baseTarget
	changeBs  bool // Onto set: the stored base changes
	review    model.AdeTaskBranch
	predicted map[string]string // predicted worktree path per branch id
	stack     []stackNode
}

func (p *rebasePlan) block(branchID, kind, format string, a ...any) {
	p.blockers = append(p.blockers, adewire.RebaseBlocker{BranchID: branchID, Kind: kind, Text: fmt.Sprintf(format, a...)})
}

func (p *rebasePlan) refusal(autostash bool) error {
	for _, bl := range p.blockers {
		if bl.Kind == "dirty" && autostash {
			continue
		}
		return invalid("%s", bl.Text)
	}
	return nil
}

func hasTrackedChanges(entries []porcelain.StatusEntry) bool {
	for _, e := range entries {
		if e.Kind != "ignored" && e.Kind != "untracked" {
			return true
		}
	}
	return false
}

// planRebase resolves target, stack and blockers; with commit it creates each stack worktree. Root
// task mutex held.
func (b *TaskBoard) planRebase(ctx context.Context, tc *taskCtx, args adewire.OntoArgs, commit bool) (*rebasePlan, error) {
	root, ok := tc.branch(args.BranchID)
	switch {
	case !ok:
		return nil, invalid("branch %s is not on a live task", args.BranchID)
	case tc.task.Kind == model.AdeTaskKindReview:
		return nil, invalid("a review task has no branch to rebase")
	case root.Kind != model.AdeBranchKindMine:
		return nil, invalid("only your own branch can be rebased")
	case root.Name == "":
		return nil, invalid("the branch of %s is not created yet", b.repoNick(tc, root))
	}
	if err := b.checkNotArchiving(tc.task.ID); err != nil {
		return nil, err
	}
	rec, err := b.deps.CodeRepos.Get(root.CodeRepoID)
	if err != nil {
		return nil, err
	}
	if rec == nil {
		return nil, invalid("code repo %s not found", root.CodeRepoID)
	}
	entry, err := b.openRepo(ctx, root.CodeRepoID)
	if err != nil {
		return nil, err
	}
	sc, err := b.baseCtxFor(ctx, entry, root.CodeRepoID)
	if err != nil {
		return nil, err
	}
	if recordedMerge(sc, root) {
		return nil, invalid("%s is merged", root.Name)
	}
	p := &rebasePlan{tc: tc, root: root, nick: tc.nick[root.CodeRepoID], predicted: map[string]string{}}
	p.stack = rebaseStack(sc, root)

	paths := make([]string, len(p.stack))
	attach := b.newAttachCache()
	for i, n := range p.stack {
		at, err := attach.worktree(ctx, n.sb)
		if err != nil {
			return nil, err
		}
		paths[i] = at.attached
		switch {
		case paths[i] != "":
		case at.detached:
			p.predicted[n.sb.ID] = at.own
		default:
			if p.predicted[n.sb.ID], err = b.worktreeDirFor(n.sb, rec.Name, ""); err != nil {
				return nil, err
			}
		}
	}
	if commit {
		if err := b.gateOwnStack(ctx, tc, p, paths); err != nil {
			return nil, err
		}
		if sc, err = b.baseCtxFor(ctx, entry, root.CodeRepoID); err != nil { // the gate may have created branches
			return nil, err
		}
	}
	p.sc = sc

	if err := b.resolveRebaseTarget(p, args); err != nil {
		return nil, err
	}
	if !p.resolved {
		return p, nil
	}
	b.fillRebaseSpec(p, paths, args)
	b.rebaseBlockers(ctx, p, entry, paths)
	p.noOp = p.blockersClear() && b.rebaseIsNoOp(ctx, entry, p)
	return p, nil
}

func (p *rebasePlan) blockersClear() bool { return len(p.blockers) == 0 }

// gateOwnStack runs the launch gate on the task's own stack branches, filling paths. Other tasks'
// branches were gated before this task's mutex was taken: waiting on a second task mutex here
// could deadlock with a rebase from the other side.
func (b *TaskBoard) gateOwnStack(ctx context.Context, tc *taskCtx, p *rebasePlan, paths []string) error {
	for i, n := range p.stack {
		if n.sb.TaskID != tc.task.ID {
			if paths[i] == "" {
				return invalid("the stack of %s changed while it was prepared: try again", p.root.Name)
			}
			continue
		}
		path, err := b.launchGate(ctx, tc, n.sb)
		if err != nil {
			return err
		}
		paths[i] = path
	}
	return nil
}

// gateForeignStack gates the stack branches of other tasks, one task mutex at a time and before
// the root task's own, so no path holds two.
func (b *TaskBoard) gateForeignStack(ctx context.Context, root model.AdeTaskBranch) error {
	if root.Name == "" || root.Kind != model.AdeBranchKindMine {
		return nil // planRebase refuses it
	}
	entry, err := b.openRepo(ctx, root.CodeRepoID)
	if err != nil {
		return err
	}
	sc, err := b.baseCtxFor(ctx, entry, root.CodeRepoID)
	if err != nil {
		return err
	}
	for _, n := range rebaseStack(sc, root) {
		if n.sb.TaskID == root.TaskID {
			continue
		}
		if err := b.gateOfTask(ctx, n.sb); err != nil {
			return err
		}
	}
	return nil
}

func (b *TaskBoard) gateOfTask(ctx context.Context, sb model.AdeTaskBranch) error {
	mu := b.taskMu(sb.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.loadTaskCtx(sb.TaskID)
	if err != nil {
		return err
	}
	_, err = b.launchGate(ctx, tc, sb)
	return err
}

// resolveRebaseTarget picks the ref the root goes onto; an unresolved base is a blocker, not an
// error.
func (b *TaskBoard) resolveRebaseTarget(p *rebasePlan, args adewire.OntoArgs) error {
	sc, root := p.sc, p.root
	switch {
	case args.QueueWith != "":
		other, ok := sc.byID[args.QueueWith]
		if !ok || other.ID == root.ID {
			return invalid("the branch to queue after must be another branch of the same repo")
		}
		t, err := b.plannerChoice(sc, &root, other)
		if err != nil {
			return err
		}
		p.review = other
		p.target = t
	case args.Onto != nil:
		t, err := b.resolveChoice(sc, &root, p.nick, *args.Onto)
		if err != nil {
			return err
		}
		p.target, p.changeBs = t, true
	default:
		br := sc.resolveBase(root)
		p.target = baseTarget{base: root.Base, baseBranchID: root.BaseBranchID, name: br.name, ref: br.ref, tip: br.tip, ok: br.ok, reason: br.reason}
	}
	p.resolved = p.target.ok
	switch p.target.reason {
	case baseParentDraft:
		p.block(root.ID, "parentDraft", "the base of %s is not created yet", root.Name)
	case baseMissing:
		p.block(root.ID, "baseMissing", "base %s no longer exists", cmpNonEmpty(p.target.name, root.Base))
	default:
		if !p.target.ok {
			p.block(root.ID, "baseMissing", "the repo has no main branch to rebase onto")
		}
	}
	return nil
}

func (b *TaskBoard) fillRebaseSpec(p *rebasePlan, paths []string, args adewire.OntoArgs) {
	sc := p.sc
	spec := model.AdeRebaseSpec{
		CodeRepoID: p.root.CodeRepoID, Repo: p.nick, Remote: sc.remote,
		OntoRef: p.target.ref, OntoName: p.target.display(sc.mainName), OntoTipBefore: p.target.tip,
		ChangeBase: p.changeBs, Push: args.Push, Autostash: args.Autostash, Review: p.review.Name,
	}
	for i, n := range p.stack {
		st := model.AdeRebaseStack{BranchID: n.sb.ID, Name: n.sb.Name, Worktree: cmpNonEmpty(paths[i], p.predicted[n.sb.ID])}
		if row, ok := localBranch(sc.inv, n.sb.Name); ok {
			st.Before = row.Tip
		}
		if n.parent < 0 {
			st.ParentRef, st.ParentName = p.target.ref, spec.OntoName
		} else {
			par := spec.Stack[n.parent]
			st.ParentRef, st.ParentName, st.ParentBefore = par.Name, par.Name, par.Before
		}
		spec.Stack = append(spec.Stack, st)
	}
	p.spec = spec
}

func (b *TaskBoard) rebaseBlockers(ctx context.Context, p *rebasePlan, entry *gitsession.RepoEntry, paths []string) {
	setups, _ := b.deps.Tasks.SetupByBranch()
	// Fresh snapshot: the launch gate may have created worktrees since planRebase.
	attach := b.newAttachCache()
	for i, n := range p.stack {
		sb := n.sb
		if busy, err := b.deps.Tasks.HasActiveStepRunOn(sb.ID); err == nil && busy {
			p.block(sb.ID, "running", "a background run is working on %s", sb.Name)
		} else if r, err := b.deps.Tasks.RunningRebaseOn(sb.ID); err == nil && r != nil {
			p.block(sb.ID, "running", "a rebase is already running on %s", sb.Name)
		} else if name := b.claimOn(sb.ID); name != "" {
			p.block(sb.ID, "running", "script run %s is running in %s", name, sb.Name)
		}
		if s, ok := setups[sb.ID]; ok && s.State != model.AdeSetupReady {
			p.block(sb.ID, "setup", "the worktree of %s is still being prepared", sb.Name)
		}
		if at, err := attach.worktree(ctx, sb); err == nil && at.owner != nil {
			p.block(sb.ID, "attachedElsewhere", "%s is checked out in the worktree of another task (%s)", sb.Name, at.holder)
			continue
		}
		if paths[i] == "" {
			p.block(sb.ID, "noWorktree", "%s has no worktree yet: one is created", sb.Name)
			continue
		}
		status, err := entry.WorktreeStatus(ctx, paths[i])
		if err != nil {
			slog.Warn("ade: rebase status", "scope", "ade", "branch", sb.ID, "err", err)
			continue
		}
		if op := entry.WorktreeInProgress(paths[i], status); op != nil {
			p.block(sb.ID, "inProgress", "a %s is in progress in %s: abort it first", opName(op), paths[i])
		} else if hasTrackedChanges(status) {
			p.block(sb.ID, "dirty", "%s has uncommitted changes", sb.Name)
		}
	}
}

func (b *TaskBoard) rebaseIsNoOp(ctx context.Context, entry *gitsession.RepoEntry, p *rebasePlan) bool {
	tips := make([]string, len(p.stack))
	for i, st := range p.spec.Stack {
		tips[i] = st.Before
	}
	for i, n := range p.stack {
		parentTip := p.target.tip
		if n.parent >= 0 {
			parentTip = tips[n.parent]
		}
		if parentTip == "" || tips[i] == "" {
			return false
		}
		if on, err := entry.IsAncestor(ctx, parentTip, tips[i]); err != nil || !on {
			return false
		}
	}
	return true
}

func (b *TaskBoard) RebasePreview(ctx context.Context, args adewire.OntoArgs) (adewire.RebasePreview, error) {
	sb, err := b.deps.Tasks.GetBranch(args.BranchID)
	if err != nil {
		return adewire.RebasePreview{}, err
	}
	if err := b.refuseOnHost(sb.TaskID, "Rebase"); err != nil {
		return adewire.RebasePreview{}, err
	}
	mu := b.taskMu(sb.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.loadTaskCtx(sb.TaskID)
	if err != nil {
		return adewire.RebasePreview{}, err
	}
	p, err := b.planRebase(ctx, tc, args, false)
	if err != nil {
		return adewire.RebasePreview{}, err
	}
	out := adewire.RebasePreview{Suffix: agentmcp.RebaseReport(b.prompts()), Stack: []adewire.RebaseStackItem{}, Blockers: p.blockers, NoOp: p.noOp}
	if out.Blockers == nil {
		out.Blockers = []adewire.RebaseBlocker{}
	}
	if p.resolved {
		out.Prompt = rebasePromptText(b.prompts(), p.spec)
		for _, st := range p.spec.Stack {
			out.Stack = append(out.Stack, adewire.RebaseStackItem{BranchID: st.BranchID, Name: st.Name, Worktree: st.Worktree, OntoRef: st.ParentRef})
		}
	}
	return out, nil
}

func (b *TaskBoard) Rebase(ctx context.Context, args adewire.RebaseArgs) (adewire.RebaseStart, error) {
	onto := adewire.OntoArgs{BranchID: args.BranchID, Onto: args.Onto, QueueWith: args.QueueWith, Push: args.Push, Autostash: args.Autostash}
	root, err := b.deps.Tasks.GetBranch(args.BranchID)
	if err != nil {
		return adewire.RebaseStart{}, err
	}
	if err := b.refuseOnHost(root.TaskID, "Rebase"); err != nil {
		return adewire.RebaseStart{}, err
	}
	if err := b.gateForeignStack(ctx, root); err != nil {
		return adewire.RebaseStart{}, err
	}
	mu := b.taskMu(root.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.loadTaskCtx(root.TaskID)
	if err != nil {
		return adewire.RebaseStart{}, err
	}
	// One rebase starts per repo at a time: the blockers check and the run turning running are
	// one step, so two roots never claim the same branch. Task mutex first, then this.
	startMu := b.rebaseStartMu(root.CodeRepoID)
	startMu.Lock()
	defer startMu.Unlock()
	p, err := b.planRebase(ctx, tc, onto, true)
	if err != nil {
		return adewire.RebaseStart{}, err
	}
	if err := p.refusal(args.Autostash); err != nil {
		return adewire.RebaseStart{}, err
	}
	if err := b.storeRebaseBase(p, p.noOp); err != nil {
		return adewire.RebaseStart{}, err
	}
	if p.noOp {
		b.notifyBoard()
		return adewire.RebaseStart{NoOp: true}, nil
	}
	message := args.Message
	if message == "" {
		message = rebasePromptText(b.prompts(), p.spec)
	} else {
		for _, st := range p.spec.Stack { // predicted path for a not-yet-created worktree
			if pred := p.predicted[st.BranchID]; pred != "" && pred != st.Worktree {
				message = strings.ReplaceAll(message, pred, st.Worktree)
			}
		}
	}
	raw, err := json.Marshal(p.spec)
	if err != nil {
		return adewire.RebaseStart{}, err
	}
	n, err := b.deps.Tasks.CountRebaseRuns(p.root.ID)
	if err != nil {
		return adewire.RebaseStart{}, err
	}
	run := model.AdeRun{
		ID: ids.NewID(), TaskID: tc.task.ID, StepID: rebaseStepID, BranchID: p.root.ID, Attempt: n + 1,
		State: model.AdeRunPending, Purpose: model.AdeRunPurposeRebase, SpecJSON: string(raw),
	}
	if err := b.deps.Tasks.InsertRun(run); err != nil {
		return adewire.RebaseStart{}, err
	}
	run, err = b.startRebase(run, p.spec, rebaseRunPrompt(b.prompts(), message))
	if err != nil {
		if !errors.Is(err, errBoardClosed) {
			b.failLaunch(run, err)
		}
		return adewire.RebaseStart{}, err
	}
	b.notifyBoard()
	return adewire.RebaseStart{RunID: run.ID}, nil
}

// storeRebaseBase writes the base change before the run starts, so a failed rebase keeps it.
func (b *TaskBoard) storeRebaseBase(p *rebasePlan, noOp bool) error {
	root := p.root
	var parents []parentRef
	if p.review.ID != "" {
		parents = append(parents, parentRef{id: p.review.ID})
	}
	if p.changeBs {
		parents = append(parents, parentRef{id: p.target.baseBranchID}, parentRef{repoID: root.CodeRepoID, name: p.target.base})
	}
	if len(parents) == 0 && !noOp {
		return nil
	}
	return b.writeLinks(root.ID, parents, func() error { return b.writeRebaseBase(p, noOp) })
}

func (b *TaskBoard) writeRebaseBase(p *rebasePlan, noOp bool) error {
	root := p.root
	if p.review.ID != "" {
		if err := b.deps.Tasks.SetQueuedAfter(root.ID, p.review.ID); err != nil {
			return err
		}
	}
	if p.changeBs {
		pending := root.BasePendingFrom
		changed := p.target.base != root.Base || p.target.baseBranchID != root.BaseBranchID
		if pending == "" && changed {
			old := p.sc.resolveBase(root)
			pending = cmpNonEmpty(old.name, cmpNonEmpty(root.Base, p.sc.mainName))
		}
		if noOp {
			pending = ""
		}
		if err := b.deps.Tasks.SetBranchBase(root.ID, p.target.base, p.target.baseBranchID, pending); err != nil {
			return err
		}
	}
	if noOp {
		ids := make([]string, len(p.stack))
		for i, n := range p.stack {
			ids[i] = n.sb.ID
		}
		return b.deps.Tasks.ClearBasePending(ids)
	}
	return nil
}

func (b *TaskBoard) startRebase(run model.AdeRun, spec model.AdeRebaseSpec, prompt string) (model.AdeRun, error) {
	root := spec.Stack[0]
	if err := b.deps.Logs.Reset(repos.AdeLogRun, run.ID, run.TaskID); err != nil {
		return run, err
	}
	if !b.track() {
		return run, errBoardClosed
	}
	started := false
	defer func() {
		if !started {
			b.untrack()
		}
	}()
	now := b.deps.Now().UnixMilli()
	sessionID, agentSessionID := ids.NewID(), ids.NewID()
	agent := b.deps.Agent.Active()
	if err := b.deps.Sessions.InsertHeadless(model.AdeSession{
		ID: sessionID, Mode: model.AdeSessionModeHeadless, TaskID: run.TaskID, BranchID: run.BranchID, StepID: rebaseStepID,
		RunID: run.ID, AgentSessionID: agentSessionID, Cwd: root.Worktree, Provider: agent.ID(), State: model.AdeSessionStateRunning, StartedAt: now, LastActiveAt: now,
	}); err != nil {
		return run, err
	}
	b.notifySessions()
	b.sessionOps.put(sessionID, b.startSessionOp(b.ctx, opRebase, run.TaskID, agent.Label(), ""))
	b.cancelRunOp(b.sessionOps.peek(sessionID), run.ID)
	defer func() {
		if !started {
			b.finishRunOp(sessionID, outcome{state: model.AdeRunFailed, note: "The rebase did not start."})
		}
	}()
	running := model.AdeRunRunning
	updated, err := b.deps.Tasks.UpdateRun(run.ID, model.AdeRunPatch{State: &running, StartedAt: &now, SessionID: &sessionID})
	if err != nil {
		return run, err
	}
	b.emitRuns(updated)
	runCtx, endRun := b.beginLive(b.live, run.ID)
	started = true
	go func() {
		defer b.untrack()
		defer endRun()
		b.superviseAgent(runCtx, updated, agentLaunch{
			def: b.rebaseDef(agent), agent: agent, sessionID: sessionID, path: root.Worktree, prompt: prompt, timeout: b.rebaseTimeout(),
			git: &agentmcp.GitGrant{Worktrees: rebaseWorktrees(spec), Push: spec.Push},
		})
	}()
	return updated, nil
}

// completeRebase verifies the result in git, then settles the run; f is the agent's last
// finish_step call, nil if none.
func (b *TaskBoard) completeRebase(run model.AdeRun, sessionID string, f *agentmcp.Finish, end outcome) {
	spec, err := specOf(run)
	if err != nil {
		slog.Warn("ade: rebase spec", "scope", "ade", "run", run.ID, "err", err)
		return
	}
	vctx, cancel := context.WithTimeout(b.ctx, verifyTimeout)
	defer cancel()
	chk := b.verifyRebase(vctx, spec)
	out := decideRebaseOutcome(f, chk, end)
	mu := b.taskMu(run.TaskID)
	mu.Lock()
	defer mu.Unlock()
	b.settleRebase(run.ID, sessionID, spec, out, false)
}

// settleRebase stores a rebase run's outcome and releases the step runs held behind it; unless
// force, a finished run is left alone.
func (b *TaskBoard) settleRebase(runID, sessionID string, spec model.AdeRebaseSpec, out outcome, force bool) {
	cur, err := b.deps.Tasks.GetRun(runID)
	if err != nil || (!force && cur.State != model.AdeRunRunning) {
		return
	}
	now := b.deps.Now().UnixMilli()
	b.finishRunOp(sessionID, out)
	b.stopHeadlessSession(sessionID, now, out)
	updated, err := b.deps.Tasks.UpdateRun(runID, model.AdeRunPatch{
		State: &out.state, Note: &out.note, Summary: &out.summary, ExitCode: out.exit, FinishedAt: &now,
		Outcome: storedOutcome(out.out),
	})
	if err != nil {
		slog.Warn("ade: record rebase outcome", "scope", "ade", "run", runID, "err", err)
		return
	}
	b.emitRuns(updated)
	if out.state == model.AdeRunDone && out.out.Rebase != nil && out.out.Rebase.Verified {
		ids := make([]string, len(spec.Stack))
		for i, st := range spec.Stack {
			ids[i] = st.BranchID
		}
		if err := b.deps.Tasks.ClearBasePending(ids); err != nil {
			slog.Warn("ade: clear pending base", "scope", "ade", "run", runID, "err", err)
		}
	}
	b.releaseRebaseGate(cur.TaskID, spec)
	b.notifyBoard()
}

func (b *TaskBoard) releaseRebaseGate(taskID string, spec model.AdeRebaseSpec) {
	for _, st := range spec.Stack {
		sb, err := b.deps.Tasks.GetBranch(st.BranchID)
		if err != nil {
			continue
		}
		if sb.TaskID == taskID {
			b.launchHeldLocked(sb)
			continue
		}
		b.goTracked(func() {
			mu := b.taskMu(sb.TaskID)
			mu.Lock()
			defer mu.Unlock()
			b.launchHeldLocked(sb)
		})
	}
}

// finishable is a rebase run a user took over: stuck or failed, so only a finish_step call settles
// it.
func finishable(run model.AdeRun) bool {
	return run.State == model.AdeRunStuck || run.State == model.AdeRunFailed
}

// applyRebaseFinish applies a finish_step call of a taken-over rebase run; git decides again. It
// verifies before taking the task mutex, then re-checks the run under it.
func (b *TaskBoard) applyRebaseFinish(run model.AdeRun, f agentmcp.Finish) {
	spec, err := specOf(run)
	if err != nil {
		slog.Warn("ade: rebase spec", "scope", "ade", "run", run.ID, "err", err)
		return
	}
	if !finishable(run) {
		return
	}
	vctx, cancel := context.WithTimeout(b.ctx, verifyTimeout)
	defer cancel()
	chk := b.verifyRebase(vctx, spec)
	mu := b.taskMu(run.TaskID)
	mu.Lock()
	defer mu.Unlock()
	cur, err := b.deps.Tasks.GetRun(run.ID)
	if err != nil || !finishable(cur) {
		return
	}
	if latest, err := b.deps.Tasks.LatestRebaseRun(cur.BranchID); err != nil || latest == nil || latest.ID != cur.ID {
		return
	}
	end := outcome{}
	if cur.Outcome != nil {
		end.out = *cur.Outcome
	}
	b.settleRebase(cur.ID, "", spec, decideRebaseOutcome(&f, chk, end), true)
}

// AbortRebase aborts the operation in a branch worktree; the base stays changed, so the pending
// rebase still shows.
func (b *TaskBoard) AbortRebase(ctx context.Context, args adewire.BranchArgs) error {
	sb, err := b.deps.Tasks.GetBranch(args.BranchID)
	if err != nil {
		return err
	}
	if err := b.leaveRebase(ctx, sb); err != nil {
		return err
	}
	b.recordAbort(ctx, sb) // verifies in git outside the task mutex
	b.notifyBoard()
	return nil
}

// leaveRebase runs the abort in the worktree under the task mutex.
func (b *TaskBoard) leaveRebase(ctx context.Context, sb model.AdeTaskBranch) error {
	mu := b.taskMu(sb.TaskID)
	mu.Lock()
	defer mu.Unlock()
	if sb.Name == "" {
		return invalid("the branch is not created yet")
	}
	if r, err := b.deps.Tasks.RunningRebaseOn(sb.ID); err != nil {
		return err
	} else if running, err := b.deps.Tasks.HasRunningOn(sb.ID); err != nil {
		return err
	} else if r != nil || running {
		return invalid("stop the run first")
	}
	wt, err := b.worktreeOf(ctx, sb)
	if err != nil {
		return err
	}
	if wt == "" {
		return invalid("no rebase is in progress in %s: it has no worktree", sb.Name)
	}
	entry, err := b.openRepo(ctx, sb.CodeRepoID)
	if err != nil {
		return err
	}
	status, err := entry.WorktreeStatus(ctx, wt)
	if err != nil {
		return err
	}
	if entry.WorktreeInProgress(wt, status) == nil {
		return invalid("no rebase is in progress in %s", wt)
	}
	if err := entry.WorktreeAbort(ctx, wt); err != nil {
		return invalid("could not abort: %s", err)
	}
	return nil
}

// stackRebaseRun is the latest rebase run covering sb: rooted at sb, else at the nearest branch
// below it.
func (b *TaskBoard) stackRebaseRun(sb model.AdeTaskBranch) (*model.AdeRun, error) {
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return nil, err
	}
	// The parent rule is stackParent's, over the repo's live rows read once.
	sc := &boardCtx{byID: map[string]model.AdeTaskBranch{}, byName: map[string]model.AdeTaskBranch{}}
	for _, br := range live {
		if br.CodeRepoID != sb.CodeRepoID {
			continue
		}
		sc.byID[br.ID] = br
		if br.Name != "" {
			putByName(sc.byName, br)
		}
	}
	seen := map[string]bool{}
	for cur := sb; !seen[cur.ID]; {
		seen[cur.ID] = true
		run, err := b.deps.Tasks.LatestRebaseRun(cur.ID)
		if err != nil || run != nil {
			return run, err
		}
		next, ok := sc.byID[stackParent(sc, cur)]
		if !ok {
			return nil, nil
		}
		cur = next
	}
	return nil, nil
}

func (b *TaskBoard) recordAbort(ctx context.Context, sb model.AdeTaskBranch) {
	run, err := b.stackRebaseRun(sb)
	if err != nil || run == nil || run.Outcome == nil {
		return
	}
	sink := b.newLogSink(repos.AdeLogRun, run.ID, run.TaskID)
	sink.add(logEvent, "aborted by you")
	sink.flush()
	out := *run.Outcome
	facts := model.RebaseFacts{}
	if out.Rebase != nil {
		facts = *out.Rebase
	}
	if spec, err := specOf(*run); err == nil {
		vctx, cancel := context.WithTimeout(ctx, verifyTimeout)
		defer cancel()
		facts = b.verifyRebase(vctx, spec).facts
	}
	facts.Aborted, facts.InProgress = true, false
	out.Rebase = &facts
	mu := b.taskMu(run.TaskID)
	mu.Lock()
	updated, err := b.deps.Tasks.UpdateRun(run.ID, model.AdeRunPatch{Outcome: &out})
	mu.Unlock()
	if err != nil {
		slog.Warn("ade: record abort", "scope", "ade", "run", run.ID, "err", err)
		return
	}
	b.emitRuns(updated)
}

// reverifyRecovered reads git for rebase runs a restart interrupted and releases the step runs
// behind them.
func (b *TaskBoard) reverifyRecovered(runs []model.AdeRun) {
	for _, run := range runs {
		if b.ctx.Err() != nil {
			return
		}
		spec, err := specOf(run)
		if err != nil {
			continue
		}
		vctx, cancel := context.WithTimeout(b.ctx, verifyTimeout)
		chk := b.verifyRebase(vctx, spec)
		cancel()
		mu := b.taskMu(run.TaskID)
		mu.Lock()
		if cur, err := b.deps.Tasks.GetRun(run.ID); err == nil && cur.Outcome != nil {
			out := *cur.Outcome
			out.Rebase = &chk.facts
			if updated, err := b.deps.Tasks.UpdateRun(run.ID, model.AdeRunPatch{Outcome: &out}); err == nil {
				b.emitRuns(updated)
			}
		}
		b.releaseRebaseGate(run.TaskID, spec)
		mu.Unlock()
		b.notifyBoard()
	}
}

func (b *TaskBoard) rebaseContext(tc *taskCtx) []string {
	var lines []string
	for _, sb := range tc.branches {
		run, err := b.deps.Tasks.LatestRebaseRun(sb.ID)
		if err != nil || run == nil || run.Outcome == nil {
			continue
		}
		var what string
		switch run.Outcome.Status {
		case runoutcome.StatusFailed:
			what = "failed"
		case runoutcome.StatusBlocked:
			what = "needs input"
		case runoutcome.StatusCancelled:
			what = "was stopped"
		default:
			continue
		}
		lines = append(lines, llmprompts.AdeRebaseContextLine.Text(b.prompts(), llmprompts.RebaseContextVars{
			Branch: sb.Name, Outcome: what, Reason: run.Outcome.Reason, RunID: run.ID,
		}))
	}
	return lines
}
