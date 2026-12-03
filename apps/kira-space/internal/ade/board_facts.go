package ade

import (
	"context"
	"fmt"
	"log/slog"
	"path/filepath"
	"strings"
	"sync"

	"golang.org/x/sync/errgroup"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/ids"
)

// repoResult is one repo's computed branch facts. jobs holds the rebase-conflict check of every
// visible branch (created, resolved, unmerged), keyed by branch id; the caller decides whether to
// peek, queue or await them.
type repoResult struct {
	state      adewire.RepoState
	branches   map[string]adewire.Branch
	pairs      []adewire.Pair
	hadCommits []string
	recounted  map[string]bool // branch id -> had_commits recounted against the resolved base
	merged     map[string]model.AdeBranchMerge
	unmerged   map[string]string // branch id -> stale merged_tip to clear
	jobs       map[string]rebaseJob
	marks      []model.AdeBranchMark // integration and deploy marks a board build defers
}

// zeroBranch is a branch with only its stored meta: not created, or no git facts available.
func zeroBranch(sb model.AdeTaskBranch, base string, setup *adewire.WorktreeSetup) adewire.Branch {
	return adewire.Branch{
		ID: sb.ID, TaskID: sb.TaskID, CodeRepoID: sb.CodeRepoID, Name: sb.Name, Kind: sb.Kind, Base: base,
		BaseBranchID: sb.BaseBranchID, BasePendingFrom: sb.BasePendingFrom,
		Setup: setup, Integration: []adewire.Integration{}, Deployments: []adewire.Deployment{},
		ConflictsIfRebased: []string{}, ConflictCheck: conflictDone, Dirty: []adewire.DirtyEntry{}, AddedAt: sb.AddedAt, Origin: sb.Origin,
	}
}

func toWireSetup(s model.AdeWorktreeSetup) *adewire.WorktreeSetup {
	return &adewire.WorktreeSetup{State: s.State, StartedAt: s.StartedAt, FinishedAt: s.FinishedAt, ExitCode: s.ExitCode, Note: s.Note}
}

// boardCtx holds one repo's git inputs shared by every branch computation.
type boardCtx struct {
	// deferMarks makes saveMark collect into pending instead of writing: a board build writes them
	// after the snapshot. Refresh and wireRow keep synchronous writes.
	deferMarks bool
	markMu     sync.Mutex
	pending    []model.AdeBranchMark
	entry      *gitsession.RepoEntry
	repoID     string
	inv        []porcelain.InventoryRef
	userEmail  string
	remote     string
	mainName   string
	mainRef    string
	mainFull   string
	mainTip    string
	hasMain    bool
	caches     *repoCaches
	nowMs      int64
	resolved   map[string]resolvedRef // branch id -> resolved ref
	byName     map[string]model.AdeTaskBranch
	byID       map[string]model.AdeTaskBranch
	// P583: the repo's registered name and live rows, to tell which worktree folder belongs to which row.
	repoName string
	live     []model.AdeTaskBranch
	owners   map[string]model.AdeTaskBranch // own worktree path -> live row
	// P145 facts: configured integration targets and environments, the stored marks and env states.
	targets  []string
	envs     []model.AdeRepoEnv
	envState map[string]model.AdeEnvState
	marks    map[string][]model.AdeBranchMark // branch id -> marks
}

// ownerOf is the display owner of a ref: empty for the user's own commits.
func (sc *boardCtx) ownerOf(row porcelain.InventoryRef) string {
	if sc.userEmail != "" && strings.EqualFold(row.AuthorEmail, sc.userEmail) {
		return ""
	}
	return row.AuthorName
}

// baseReason says why a base did not resolve.
type baseReason string

const (
	baseParentDraft baseReason = "parentDraft"
	baseMissing     baseReason = "baseMissing"
)

// baseRef is a branch's resolved latest base. ref is the spelling git takes (a short local name, or
// <remote>/<short>); row is its inventory row, empty for main.
type baseRef struct {
	tip      string
	branchID string
	owner    string
	name     string
	ref      string
	full     string
	row      porcelain.InventoryRef
	ok       bool
	reason   baseReason
}

// resolveBase is the one base rule (P241): a live planner parent by id, main for ” or the main
// short name, another live planner branch of the repo by name, else the default remote's branch,
// else the local one.
func (sc *boardCtx) resolveBase(sb model.AdeTaskBranch) baseRef {
	if sb.BaseBranchID != "" {
		if other, ok := sc.byID[sb.BaseBranchID]; ok && other.ID != sb.ID {
			if other.Name == "" {
				return baseRef{reason: baseParentDraft}
			}
			if br, ok := sc.plannerRef(other); ok {
				return br
			}
			return baseRef{name: other.Name, reason: baseMissing}
		}
	}
	if sb.Base == "" || sb.Base == sc.mainName {
		return baseRef{tip: sc.mainTip, name: sc.mainName, ref: sc.mainRef, full: sc.mainFull, ok: sc.hasMain}
	}
	if other, ok := sc.byName[sb.Base]; ok && other.ID != sb.ID {
		if br, ok := sc.plannerRef(other); ok {
			return br
		}
	}
	if row, ok := resolveBaseRow(sc.inv, sb.Base, sc.remote); ok {
		return baseRef{tip: row.Tip, owner: sc.ownerOf(row), name: sb.Base, ref: refSpelling(row), full: row.Ref, row: row, ok: true}
	}
	return baseRef{name: sb.Base, reason: baseMissing}
}

// plannerRef resolves another planner branch by its own name (local first).
func (sc *boardCtx) plannerRef(other model.AdeTaskBranch) (baseRef, bool) {
	row, found := resolveQueuedRef(sc.inv, other.Name, sc.remote)
	if !found {
		return baseRef{}, false
	}
	owner := ""
	if other.Kind != model.AdeBranchKindMine {
		owner = sc.ownerOf(row)
	}
	return baseRef{tip: row.Tip, branchID: other.ID, owner: owner, name: other.Name, ref: refSpelling(row), full: row.Ref, row: row, ok: true}, true
}

type branchOut struct {
	wb       adewire.Branch
	pi       *pairItem
	tip, ref string
	hadNew   bool
	// recounted is the had_commits recounted against the resolved base (nil = none pending).
	recounted *bool
	merged    *model.AdeBranchMerge
	// unmergedTip is the stale merged_tip of a record the build found past the current tip.
	unmergedTip *string
	job         *rebaseJob
}

// boardShared is what every repo of one board build reads from the store: loaded once, read-only.
type boardShared struct {
	configs   map[string]model.AdeRepoConfig // by code repo id
	codeRepos map[string]model.CodeRepo
	live      []model.AdeTaskBranch // every live branch row, all repos
}

func (b *TaskBoard) loadBoardShared(live []model.AdeTaskBranch) (*boardShared, error) {
	cfgs, err := b.repoConfigs()
	if err != nil {
		return nil, err
	}
	recs, err := b.deps.CodeRepos.List()
	if err != nil {
		return nil, err
	}
	s := &boardShared{configs: make(map[string]model.AdeRepoConfig, len(cfgs)), codeRepos: make(map[string]model.CodeRepo, len(recs)), live: live}
	for _, c := range cfgs {
		s.configs[c.CodeRepoID] = c
	}
	for _, r := range recs {
		s.codeRepos[r.ID] = r
	}
	return s, nil
}

// repoFacts computes one repo's branch facts. A repo that cannot be read degrades to stored-meta
// branches (logged), never failing the whole board.
func (b *TaskBoard) repoFacts(ctx context.Context, codeRepoID string, branches []model.AdeTaskBranch, setups map[string]model.AdeWorktreeSetup) *repoResult {
	return b.repoFactsWith(ctx, codeRepoID, branches, setups, nil)
}

// repoFactsWith is repoFacts reading the store-wide inputs from shared (nil loads them per repo).
func (b *TaskBoard) repoFactsWith(ctx context.Context, codeRepoID string, branches []model.AdeTaskBranch, setups map[string]model.AdeWorktreeSetup, shared *boardShared) *repoResult {
	res := &repoResult{
		state:    adewire.RepoState{CodeRepoID: codeRepoID},
		branches: make(map[string]adewire.Branch, len(branches)), pairs: []adewire.Pair{},
		recounted: map[string]bool{}, merged: map[string]model.AdeBranchMerge{}, unmerged: map[string]string{}, jobs: map[string]rebaseJob{},
	}
	setupOf := func(id string) *adewire.WorktreeSetup {
		if s, ok := setups[id]; ok {
			return toWireSetup(s)
		}
		return nil
	}
	fallback := func() {
		for _, sb := range branches {
			res.branches[sb.ID] = zeroBranch(sb, sb.Base, setupOf(sb.ID))
		}
	}
	entry, err := b.openRepo(ctx, codeRepoID)
	if err != nil {
		slog.Warn("ade board: open repo", "scope", "ade", "repo", codeRepoID, "err", err)
		fallback()
		return res
	}
	remote, _ := entry.DefaultRemote(ctx)
	res.state.Remote, res.state.LastFetchAt = remote, lastFetchAt(entry)
	if err := b.collectRepo(ctx, entry, codeRepoID, branches, setupOf, shared, res); err != nil {
		slog.Warn("ade board: repo facts", "scope", "ade", "repo", codeRepoID, "err", err)
		res.hadCommits, res.recounted, res.merged, res.unmerged, res.jobs, res.pairs = nil, map[string]bool{}, map[string]model.AdeBranchMerge{}, map[string]string{}, map[string]rebaseJob{}, []adewire.Pair{}
		fallback()
	}
	return res
}

func (b *TaskBoard) collectRepo(ctx context.Context, entry *gitsession.RepoEntry, codeRepoID string, branches []model.AdeTaskBranch, setupOf func(string) *adewire.WorktreeSetup, shared *boardShared, res *repoResult) error {
	inv, err := entry.BranchInventory(ctx)
	if err != nil {
		return err
	}
	mainRefName, mainTip, hasMain, err := entry.MainRef(ctx)
	if err != nil {
		return err
	}
	userEmail, err := entry.ConfigValue(ctx, "user.email")
	if err != nil {
		return err
	}
	remote := res.state.Remote
	caches, rebaseC := b.cachesFor(codeRepoID)
	sc := &boardCtx{
		entry: entry, repoID: codeRepoID, inv: inv, userEmail: userEmail, remote: remote, mainTip: mainTip,
		hasMain: hasMain, caches: caches, nowMs: b.deps.Now().UnixMilli(),
		resolved: map[string]resolvedRef{}, byName: map[string]model.AdeTaskBranch{}, byID: map[string]model.AdeTaskBranch{},
		deferMarks: shared != nil,
	}
	if hasMain {
		sc.mainName, sc.mainRef = mainDisplay(mainRefName)
		sc.mainFull = mainRefName
	}
	res.state.MainName = sc.mainName
	if err := b.loadFacts(sc, branches, shared); err != nil {
		return err
	}
	if err := b.loadOwners(sc, shared); err != nil {
		return err
	}
	for _, sb := range branches {
		sc.byID[sb.ID] = sb
		if sb.Name == "" {
			continue
		}
		putByName(sc.byName, sb)
		row, found := resolveQueuedRef(inv, sb.Name, remote)
		sc.resolved[sb.ID] = resolvedRef{row: row, found: found}
	}

	outs := make([]branchOut, len(branches))
	g, gctx := errgroup.WithContext(ctx)
	g.SetLimit(boardFanOut)
	for i, sb := range branches {
		g.Go(func() error {
			out, err := b.computeBranch(gctx, sc, sb, rebaseC, setupOf(sb.ID))
			outs[i] = out
			return err
		})
	}
	if err := g.Wait(); err != nil {
		return err
	}
	res.marks = sc.pending

	var items []pairItem
	tips, refs := map[string]string{}, map[string]string{}
	var existing []string
	for i, sb := range branches {
		o := outs[i]
		res.branches[sb.ID] = o.wb
		if o.hadNew {
			res.hadCommits = append(res.hadCommits, sb.ID)
		}
		if o.recounted != nil {
			res.recounted[sb.ID] = *o.recounted
		}
		if o.merged != nil {
			res.merged[sb.ID] = *o.merged
		}
		if o.unmergedTip != nil {
			res.unmerged[sb.ID] = *o.unmergedTip
		}
		if o.job != nil {
			res.jobs[sb.ID] = *o.job
		}
		if o.tip != "" {
			existing = append(existing, sb.ID)
			tips[sb.ID], refs[sb.ID] = o.tip, o.ref
		}
		if o.pi != nil {
			items = append(items, *o.pi)
		}
	}
	if len(items) < 2 {
		return nil
	}
	ancestry, err := computeAncestry(ctx, entry, caches, existing, tips, refs)
	if err != nil {
		return err
	}
	for _, p := range computePairFacts(entry, caches, b.checker, codeRepoID, ancestry, items) {
		res.pairs = append(res.pairs, adewire.Pair{A: p.A, B: p.B, Shared: nonNil(p.Shared), Conflicts: nonNil(p.Conflicts), Checking: p.Checking, CheckFailed: p.Failed})
	}
	return nil
}

func nonNil(s []string) []string {
	if s == nil {
		return []string{}
	}
	return s
}

// computeBranch assembles one branch's wire facts.
func (b *TaskBoard) computeBranch(ctx context.Context, sc *boardCtx, sb model.AdeTaskBranch, rebaseC *rebaseCache, setup *adewire.WorktreeSetup) (branchOut, error) {
	baseName := sb.Base
	if baseName == "" {
		baseName = sc.mainName
	}
	out := branchOut{wb: zeroBranch(sb, baseName, setup)}
	rr, resolved := sc.resolved[sb.ID]
	if sb.Name == "" || !resolved || !rr.found {
		out.wb.BranchMissing = b.branchMissing(sc, sb, resolved)
		return out, nil
	}
	row := rr.row
	wb := &out.wb
	out.tip, out.ref = row.Tip, row.Ref
	wb.Tip, wb.Owner = row.Tip, sc.ownerOf(row)
	lastCommit := row.CommitterUnix * 1000
	wb.LastCommitAt = &lastCommit
	b.fillAttach(sc, wb, sb, row.WorktreePath)
	if wb.Worktree == "" && wb.Setup != nil && wb.Setup.State == "ready" {
		wb.Setup = nil // worktree gone (archive, restore): a ready setup row is stale
	}
	if err := sc.fillUpstream(ctx, wb, sb, row); err != nil {
		return out, err
	}

	base := sc.resolveBase(sb)
	wb.BaseBranchID, wb.BaseOwner = base.branchID, base.owner
	wb.BaseMissing = base.reason == baseMissing
	if base.name != "" {
		baseName, wb.Base = base.name, base.name
	}
	var files []porcelain.FileChange
	if base.ok {
		rf, err := rangeFacts(ctx, sc.entry, sc.caches, base.tip, row.Tip)
		if err != nil {
			return out, err
		}
		wb.Ahead, wb.Behind = rf.Ahead, rf.Behind
		files = rf.Files
	}
	depth, err := sc.mainDepth(ctx, sb, row, wb.Ahead)
	if err != nil {
		return out, err
	}

	if wb.Worktree != "" {
		status, err := sc.entry.WorktreeStatus(ctx, wb.Worktree)
		if err != nil {
			return out, err
		}
		for _, d := range toDirtyEntries(status) {
			wb.Dirty = append(wb.Dirty, adewire.DirtyEntry{Code: d.Code, Path: d.Path})
		}
		wb.DirtyToken = gitsession.DirtyToken(status)
		wb.RebaseInProgress = sc.entry.WorktreeInProgress(wb.Worktree, status) != nil
	}

	if sb.Kind == model.AdeBranchKindMine && base.ok {
		wb.Integration = b.integrationFacts(ctx, sc, sb, base.tip, row.Tip)
		wb.Deployments = b.deploymentFacts(ctx, sc, sb, base.tip, row.Tip)
	}

	sc.mergedFacts(sb, row, depth, base.ok && (wb.Ahead > 0 || row.Tip != base.tip), base.ok, wb, &out)

	if sb.Kind == model.AdeBranchKindMine || sb.Kind == model.AdeBranchKindReview {
		out.pi = &pairItem{Item: sb.ID, Tip: row.Tip, Kind: sb.Kind, Merged: wb.MergedIntoMain, Files: filesSet(files)}
	}
	switch {
	case wb.MergedIntoMain:
	case base.reason == baseParentDraft:
		wb.ConflictCheck, wb.ConflictCheckReason = conflictFailed, "base branch is not created yet"
	case !base.ok:
		wb.ConflictCheck, wb.ConflictCheckReason = conflictFailed, fmt.Sprintf("base %s not found", baseName)
	default:
		out.job = &rebaseJob{
			repoID: sc.repoID, key: rebaseKey{BaseTip: base.tip, Tip: row.Tip}, cache: rebaseC,
			run: mergeTreeRun(sc.entry), branch: sb.Name, base: baseName,
		}
	}
	return out, nil
}

// mergedFacts sets the merged wire facts of one row and the writes they imply (record, clear, latch,
// recount). ownCommits is the evidence the branch holds commits of its own over its resolved base:
// ahead of it, or off its tip (it merged into the base, which moved on). baseOK is false while the
// base does not resolve.
func (sc *boardCtx) mergedFacts(sb model.AdeTaskBranch, row porcelain.InventoryRef, depth int, ownCommits, baseOK bool, wb *adewire.Branch, out *branchOut) {
	hadCommits := sb.HadCommits || wb.Ahead > 0
	if sb.RecountCommits {
		// An upgraded latch counted the base's commits too: it holds only with evidence of own commits.
		// A branch sitting on its base's tip with none reads as never committed.
		hadCommits = baseOK && ownCommits
		if baseOK {
			out.recounted = &hadCommits
		}
	} else {
		out.hadNew = hadCommits && !sb.HadCommits
	}
	// A merge recorded before P757 has no tip: it is re-validated here and kept at the current tip.
	recorded := sb.MergedAt != nil && sb.MergedTip == row.Tip
	byAncestor := sc.hasMain && depth == 0 && hadCommits
	wb.MergedIntoMain = mergedRule(sc.hasMain && depth == 0, hadCommits, recorded)
	switch {
	case recorded:
		wb.MergedAt = sb.MergedAt
	case byAncestor:
		at := sc.nowMs
		if sb.MergedAt != nil && sb.MergedTip == "" {
			at = *sb.MergedAt
		}
		wb.MergedAt = &at
		out.merged = &model.AdeBranchMerge{At: at, Tip: row.Tip}
	case sb.MergedAt != nil:
		stale := sb.MergedTip
		out.unmergedTip = &stale
	}
}

// fillUpstream sets the tracked upstream, falling back to a same-named remote branch.
func (sc *boardCtx) fillUpstream(ctx context.Context, wb *adewire.Branch, sb model.AdeTaskBranch, row porcelain.InventoryRef) error {
	wb.Upstream, wb.UpstreamAhead, wb.UpstreamBehind = row.Upstream, row.UpstreamAhead, row.UpstreamBehind
	if row.Upstream != "" {
		return nil
	}
	twin, ahead, behind, ok, err := remoteTwin(ctx, sc.entry, sc.caches, sc.inv, row, sc.remote)
	if err != nil || !ok {
		return err
	}
	wb.Upstream, wb.UpstreamAhead, wb.UpstreamBehind = twin.Ref, ahead, behind
	return nil
}

// recordedMerge reports whether the stored merge of sb holds at the branch's current tip. Readers
// that work from stored rows use it: a record at an older tip is stale.
func recordedMerge(sc *boardCtx, sb model.AdeTaskBranch) bool {
	if sb.MergedAt == nil || sb.Name == "" {
		return false
	}
	row, ok := resolveQueuedRef(sc.inv, sb.Name, sc.remote)
	return ok && row.Tip == sb.MergedTip
}

// mainDepth is the branch's commit count over main; baseAhead is reused when main is the base.
func (sc *boardCtx) mainDepth(ctx context.Context, sb model.AdeTaskBranch, row porcelain.InventoryRef, baseAhead int) (int, error) {
	if !sc.hasMain {
		return 0, nil
	}
	if sb.BaseBranchID == "" && (sb.Base == "" || sb.Base == sc.mainName) {
		return baseAhead, nil
	}
	ahead, _, err := aheadBehind(ctx, sc.entry, sc.caches, row.Tip, sc.mainTip)
	return ahead, err
}

// loadFacts reads the configured integration targets, environments, stored marks and env states of
// one repo into sc.
func (b *TaskBoard) loadFacts(sc *boardCtx, branches []model.AdeTaskBranch, shared *boardShared) error {
	if shared != nil {
		if c, ok := shared.configs[sc.repoID]; ok {
			sc.targets, sc.envs = withoutMain(c.IntegrationBranches, sc.mainName), c.Environments
		}
	} else {
		configs, err := b.repoConfigs()
		if err != nil {
			return err
		}
		for _, c := range configs {
			if c.CodeRepoID == sc.repoID {
				sc.targets, sc.envs = withoutMain(c.IntegrationBranches, sc.mainName), c.Environments
			}
		}
	}
	var err error
	if b.deps.Facts == nil {
		return nil
	}
	ids := make([]string, 0, len(branches))
	for _, sb := range branches {
		if sb.Kind == model.AdeBranchKindMine && sb.Name != "" {
			ids = append(ids, sb.ID)
		}
	}
	if sc.marks, err = b.deps.Facts.Marks(ids); err != nil {
		return err
	}
	sc.envState, err = b.deps.Facts.EnvStates(sc.repoID)
	return err
}

// loadOwners reads the repo's live rows and the folder each one owns.
func (b *TaskBoard) loadOwners(sc *boardCtx, shared *boardShared) error {
	var rec *model.CodeRepo
	var live []model.AdeTaskBranch
	if shared != nil {
		if r, ok := shared.codeRepos[sc.repoID]; ok {
			rec = &r
		}
		live = shared.live
	} else {
		var err error
		if rec, err = b.deps.CodeRepos.Get(sc.repoID); err != nil {
			return err
		}
		if rec != nil {
			if live, err = b.deps.Tasks.BranchesLive(); err != nil {
				return err
			}
		}
	}
	if rec == nil {
		return nil
	}
	sc.repoName = rec.Name
	for _, row := range live {
		if row.CodeRepoID == sc.repoID {
			sc.live = append(sc.live, row)
		}
	}
	sc.owners = b.worktreeOwners(rec.Name, sc.live, sc.repoID)
	return nil
}

// putByName indexes sb by its name; the owner row of a shared name wins over an adopted one, and of two
// adopted rows the older wins.
func putByName(m map[string]model.AdeTaskBranch, sb model.AdeTaskBranch) {
	cur, ok := m[sb.Name]
	switch {
	case !ok, cur.ID == sb.ID, cur.Adopted && !sb.Adopted:
		m[sb.Name] = sb
	case !cur.Adopted && sb.Adopted:
	case sb.AddedAt < cur.AddedAt:
		m[sb.Name] = sb
	}
}

// branchMissing is true for a row of this app's own worktree whose branch and folder are gone: removed
// outside Kira Space (a removal through exec detaches the row). A row still being set up is not missing.
func (b *TaskBoard) branchMissing(sc *boardCtx, sb model.AdeTaskBranch, resolved bool) bool {
	if !resolved || sb.Kind != model.AdeBranchKindMine || sb.Name == "" || !ids.Is(ids.Worktree, sb.WorktreeDir) || branchExists(sc.inv, sb.Name) {
		return false
	}
	if _, err := fileservice.Host().Lstat(b.ownWorktreePath(sc.repoName, sb)); err == nil {
		return false
	}
	return !b.setupRunning(sb.ID)
}

// fillAttach sets the row's worktree to where its branch is checked out for it, and the detached and
// shared facts. holder is the path where git has the branch checked out.
func (b *TaskBoard) fillAttach(sc *boardCtx, wb *adewire.Branch, sb model.AdeTaskBranch, holder string) {
	own := b.ownWorktreePath(sc.repoName, sb)
	ownExists := false
	if own != "" {
		_, err := fileservice.Host().Lstat(own)
		ownExists = err == nil
	}
	at := resolveAttachment(sb, own, holder, sc.owners, ownExists)
	wb.Worktree = at.attached
	if at.detached {
		h := adewire.BranchHolder{Kind: holderNone}
		switch {
		case at.owner != nil:
			h = adewire.BranchHolder{Kind: holderTask, TaskID: at.owner.TaskID, BranchID: at.owner.ID, Worktree: at.holder}
		case at.holder != "" && filepath.Clean(at.holder) == filepath.Clean(sc.entry.Summary.Root):
			h = adewire.BranchHolder{Kind: holderMain, Worktree: at.holder}
		case at.holder != "":
			h = adewire.BranchHolder{Kind: holderOther, Worktree: at.holder}
		}
		wb.Detached = &adewire.BranchDetached{Worktree: own, Holder: h, Head: headIn(sc.inv, own)}
	}
	for _, peer := range sc.live {
		if peer.ID == sb.ID || peer.Name == "" || peer.Name != sb.Name {
			continue
		}
		peerAt := resolveAttachment(peer, b.ownWorktreePath(sc.repoName, peer), holder, sc.owners, false)
		wb.Shared = append(wb.Shared, adewire.BranchPeer{TaskID: peer.TaskID, BranchID: peer.ID, Attached: peerAt.attached != ""})
	}
}
