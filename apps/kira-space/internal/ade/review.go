package ade

import (
	"context"
	"log/slog"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/codeworkspace"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
	"github.com/kirathecat/kira-studio/internal/ids"
)

// ReviewWindowOpen is OpenReviewWindow's outcome: Existing means the window was already open, so
// the caller only focuses it.
type ReviewWindowOpen struct {
	Key      string
	Title    string
	Order    int
	Existing bool
}

func refSpelling(row porcelain.InventoryRef) string {
	if row.Remote == "" {
		return row.Short
	}
	return row.Remote + "/" + row.Short
}

type reviewRefs struct {
	inv          []porcelain.InventoryRef
	remote       string // default remote, "" when none
	branch       porcelain.InventoryRef
	base         baseRef
	baseSpelling string
}

func (b *TaskBoard) reviewRefs(ctx context.Context, entry *gitsession.RepoEntry, sb model.AdeTaskBranch) (reviewRefs, error) {
	inv, err := entry.BranchInventory(ctx)
	if err != nil {
		return reviewRefs{}, err
	}
	remote, _ := entry.DefaultRemote(ctx)
	row, ok := resolveQueuedRef(inv, sb.Name, remote)
	if !ok {
		return reviewRefs{}, invalid("branch %s not found in its repo", sb.Name)
	}
	sc, err := b.baseCtxFor(ctx, entry, sb.CodeRepoID)
	if err != nil {
		return reviewRefs{}, err
	}
	br := sc.resolveBase(sb)
	out := reviewRefs{inv: inv, remote: remote, branch: row, base: br}
	switch {
	case br.ok:
		out.baseSpelling = br.ref
		return out, nil
	case br.reason == baseMissing:
		out.baseSpelling = cmpNonEmpty(sb.Base, br.name)
		return out, nil
	case br.reason == baseParentDraft:
		return reviewRefs{}, invalid("the base of %s is not created yet", sb.Name)
	}
	return reviewRefs{}, invalid("the repo has no main branch to review against")
}

// reviewSpellings is the review session's branch key and the base. The key follows the ref
// spelling (local short name, else remote-qualified), so a session under the other spelling moves
// to the current one first.
func (b *TaskBoard) reviewSpellings(ctx context.Context, entry *gitsession.RepoEntry, sb model.AdeTaskBranch) (branch, base string, err error) {
	refs, err := b.reviewRefs(ctx, entry, sb)
	if err != nil {
		return "", "", err
	}
	branch = refSpelling(refs.branch)
	b.adoptReviewSession(ctx, entry.Summary.RepoID, sb.Name, refs.remote, branch)
	return branch, refs.baseSpelling, nil
}

func (b *TaskBoard) adoptReviewSession(ctx context.Context, repoID, short, remote, current string) {
	if b.deps.Registry == nil || b.deps.Registry.Review == nil {
		return
	}
	for _, other := range []string{short, remote + "/" + short} {
		if remote == "" && other != short {
			continue
		}
		if other == current {
			continue
		}
		if err := b.deps.Registry.Review.AdoptSession(ctx, repoID, other, current); err != nil {
			slog.Warn("ade: adopt review session", "scope", "ade", "branch", current, "err", err)
		}
	}
}

func (b *TaskBoard) reviewTarget(ctx context.Context, tc *taskCtx, sb model.AdeTaskBranch) (adewire.ReviewWindowTarget, error) {
	entry, err := b.openRepo(ctx, sb.CodeRepoID)
	if err != nil {
		return adewire.ReviewWindowTarget{}, err
	}
	branch, base, err := b.reviewSpellings(ctx, entry, sb)
	if err != nil {
		return adewire.ReviewWindowTarget{}, err
	}
	worktree, err := b.worktreeOf(ctx, sb)
	if err != nil {
		return adewire.ReviewWindowTarget{}, err
	}
	return adewire.ReviewWindowTarget{
		TaskID: tc.task.ID, BranchID: sb.ID, CodeRepoID: sb.CodeRepoID, GitRepoID: entry.Summary.RepoID,
		Branch: branch, Base: base, Worktree: worktree,
		ChangeRequest: b.linkedChangeRequest(ctx, entry, tc.task.HostURL),
	}, nil
}

// linkedChangeRequest is the change request number the task's link names when it points at entry's
// host repo; else 0.
func (b *TaskBoard) linkedChangeRequest(ctx context.Context, entry *gitsession.RepoEntry, hostURL string) int {
	if hostURL == "" || b.deps.Registry == nil || b.deps.Registry.Hosts.Registry == nil {
		return 0
	}
	p, _, link, ok := b.deps.Registry.Hosts.Registry.ParseBranchLink(ctx, hostURL)
	if !ok || link.Issue || link.Number <= 0 {
		return 0
	}
	hp, hr, ok := entry.HostRepo(ctx)
	if !ok || hp.ID() != p.ID() {
		return 0
	}
	if strings.EqualFold(hr.Host, link.Repo.Host) && strings.EqualFold(hr.Owner, link.Repo.Owner) && strings.EqualFold(hr.Name, link.Repo.Name) {
		return link.Number
	}
	return 0
}

// changeRequestURL is the branch's change request link: the task link's if it names this repo, else
// the host's lookup.
func (b *TaskBoard) changeRequestURL(ctx context.Context, sb model.AdeTaskBranch, hostURL string) string {
	if sb.Name == "" || (sb.Kind != model.AdeBranchKindMine && sb.Kind != model.AdeBranchKindReview) {
		return ""
	}
	entry, err := b.openRepo(ctx, sb.CodeRepoID)
	if err != nil {
		return ""
	}
	if n := b.linkedChangeRequest(ctx, entry, hostURL); n > 0 {
		url, _ := entry.ChangeRequestURL(ctx, n)
		return url
	}
	if res := entry.ResolveBranchChangeRequest(ctx, sb.Name); res.Kind == "ok" && len(res.ChangeRequests) > 0 {
		return res.ChangeRequests[0].URL
	}
	return ""
}

func (b *TaskBoard) reviewableBranch(tc *taskCtx, sb model.AdeTaskBranch) error {
	if sb.ArchivedAt != nil {
		return invalid("the branch is archived")
	}
	if sb.Kind != model.AdeBranchKindMine && sb.Kind != model.AdeBranchKindReview {
		return invalid("only a mine or review branch can be reviewed")
	}
	if sb.Name == "" {
		return invalid("the branch of %s is not created yet", b.repoNick(tc, sb))
	}
	return nil
}

func (b *TaskBoard) OpenReviewWindow(ctx context.Context, branchID string) (ReviewWindowOpen, error) {
	if b.deps.ReviewWindows == nil || b.deps.Windows == nil || b.deps.Registry == nil || b.deps.Registry.Review == nil {
		return ReviewWindowOpen{}, invalid("review windows are not available")
	}
	sb, err := b.deps.Tasks.GetBranch(branchID)
	if err != nil {
		return ReviewWindowOpen{}, err
	}
	if err := b.refuseOnHost(sb.TaskID, "The review panes"); err != nil {
		return ReviewWindowOpen{}, err
	}
	mu := b.taskMu(sb.TaskID)
	mu.Lock()
	defer mu.Unlock()
	tc, err := b.loadTaskCtx(sb.TaskID)
	if err != nil {
		return ReviewWindowOpen{}, err
	}
	if err := b.reviewableBranch(tc, sb); err != nil {
		return ReviewWindowOpen{}, err
	}
	if existing, err := b.deps.ReviewWindows.ByBranch(sb.ID); err != nil {
		return ReviewWindowOpen{}, err
	} else if existing != nil {
		return ReviewWindowOpen{Key: existing.WindowKey, Existing: true}, nil
	}
	tgt, err := b.reviewTarget(ctx, tc, sb)
	if err != nil {
		return ReviewWindowOpen{}, err
	}
	if err := b.promoteBranchReview(ctx, sb); err != nil {
		warnPromote(sb.ID, err)
	}
	if err := b.deps.Registry.Review.SetPinned(ctx, tgt.GitRepoID, tgt.Branch, true); err != nil {
		return ReviewWindowOpen{}, err
	}
	records, err := b.deps.Windows.List()
	if err != nil {
		return ReviewWindowOpen{}, err
	}
	order := 0
	for _, r := range records {
		if r.Order >= order {
			order = r.Order + 1
		}
	}
	key := ids.NewID()
	if err := b.deps.Windows.Create(model.WindowRecord{Key: key, Order: order}); err != nil {
		return ReviewWindowOpen{}, err
	}
	row := repos.AdeReviewWindow{WindowKey: key, TaskID: sb.TaskID, BranchID: sb.ID, CreatedAt: b.deps.Now().UnixMilli()}
	if err := b.deps.ReviewWindows.Insert(row); err != nil {
		if derr := b.deps.Windows.Delete(key); derr != nil {
			slog.Warn("ade: drop orphan review window row", "scope", "ade", "key", key, "err", derr)
		}
		return ReviewWindowOpen{}, err
	}
	title := "Review · " + b.repoNick(tc, sb) + " · " + sb.Name
	return ReviewWindowOpen{Key: key, Title: title, Order: order}, nil
}

// ReviewWindowTarget returns what a review window reviews; nil when key is no review window or its
// branch is gone.
func (b *TaskBoard) ReviewWindowTarget(ctx context.Context, key string) (*adewire.ReviewWindowTarget, error) {
	if b.deps.ReviewWindows == nil {
		return nil, nil
	}
	row, err := b.deps.ReviewWindows.ByKey(key)
	if err != nil || row == nil {
		return nil, err
	}
	sb, err := b.deps.Tasks.GetBranch(row.BranchID)
	if err != nil {
		return nil, err
	}
	tc, err := b.loadTaskCtx(row.TaskID)
	if err != nil {
		return nil, err
	}
	if sb.Name == "" || sb.ArchivedAt != nil {
		return nil, nil
	}
	tgt, err := b.reviewTarget(ctx, tc, sb)
	if err != nil {
		return nil, err
	}
	return &tgt, nil
}

func (b *TaskBoard) reviewWorktree(ctx context.Context, branchID string) (*gitsession.RepoEntry, model.AdeTaskBranch, string, error) {
	return b.taskWorktree(ctx, branchID, func(tc *taskCtx, sb model.AdeTaskBranch) error {
		if tc.task.HostID != "" {
			return notOnHost("The review panes")
		}
		return b.reviewableBranch(tc, sb)
	})
}

// ReviewWorking lists a worktree's uncommitted changes with review status, after promoting review
// state onto later commits; the path comes from the branch row.
func (b *TaskBoard) ReviewWorking(ctx context.Context, branchID string) (adewire.ReviewWorking, error) {
	entry, sb, worktree, err := b.reviewWorktree(ctx, branchID)
	if err != nil {
		return adewire.ReviewWorking{}, err
	}
	if worktree == "" {
		return adewire.ReviewWorking{
			Files: []porcelain.FileChange{}, Reviews: map[string]gitsession.ReviewFileStatus{}, Promoted: []string{}, ContentHashes: map[string]string{},
		}, nil
	}
	w, err := b.workingReviewOf(ctx, entry, sb, worktree)
	if err != nil {
		return adewire.ReviewWorking{}, err
	}
	promoted, err := w.promote(ctx)
	if err != nil {
		return adewire.ReviewWorking{}, err
	}
	head, files, err := entry.WorktreeChanges(ctx, worktree)
	if err != nil {
		return adewire.ReviewWorking{}, err
	}
	paths := make([]string, len(files))
	for i, f := range files {
		paths[i] = f.Path
	}
	read := make(map[string]gitsession.WorkingContent, len(paths))
	current := func(path string) (gitsession.WorkingContent, error) {
		if c, ok := read[path]; ok {
			return c, nil
		}
		c, err := w.current(ctx, path)
		if err == nil {
			read[path] = c
		}
		return c, err
	}
	if err := entry.CaptureWorkingRemoved(ctx, w.branch, current); err != nil {
		return adewire.ReviewWorking{}, err
	}
	reviews, err := entry.WorkingReviewStates(ctx, w.branch, paths, current)
	if err != nil {
		return adewire.ReviewWorking{}, err
	}
	memo := b.workingHashMemo(sb.CodeRepoID)
	hashes := make(map[string]string, len(paths))
	for _, path := range paths {
		if c, ok := read[path]; ok {
			hashes[path] = wireHash(c)
			continue
		}
		h, err := w.hashOf(ctx, memo, path)
		if err != nil {
			return adewire.ReviewWorking{}, err
		}
		hashes[path] = h
	}
	return adewire.ReviewWorking{
		Worktree: worktree, Head: head, Files: files, Reviews: reviews, Promoted: promoted, ContentHashes: hashes,
	}, nil
}

func (b *TaskBoard) ReviewWorkingDiff(ctx context.Context, branchID, path string) (codeworkspace.DiffContent, error) {
	entry, _, worktree, err := b.reviewWorktree(ctx, branchID)
	if err != nil {
		return codeworkspace.DiffContent{}, err
	}
	if worktree == "" {
		return codeworkspace.DiffContent{}, invalid("the branch has no worktree")
	}
	files, err := codeworkspace.Files(worktree)
	if err != nil {
		return codeworkspace.DiffContent{}, err
	}
	if _, err := files.Path(path); err != nil {
		return codeworkspace.DiffContent{}, invalid("bad path: %v", err)
	}
	_, head, err := entry.WorktreeHead(ctx, worktree)
	if err != nil {
		return codeworkspace.DiffContent{}, err
	}
	cf := entry.CatFile()
	if cf == nil {
		return codeworkspace.DiffContent{}, invalid("the repo is closing")
	}
	d, err := codeworkspace.ReadDiffAt(ctx, cf, worktree, head, path)
	if err != nil {
		return d, err
	}
	d.ContentHash = wireHash(workingSide(d.Worktree))
	return d, nil
}

// closeTaskWindows closes the task's review and Files windows and drops their records; review
// sessions stay pinned.
func (b *TaskBoard) closeTaskWindows(tc *taskCtx) {
	taskID := tc.task.ID
	if key, ok := b.filesWindowKey(taskID); ok {
		if b.deps.CloseWindow != nil {
			b.deps.CloseWindow(key)
		}
		b.ForgetFilesWindow(key)
	}
	if b.deps.ReviewWindows == nil {
		return
	}
	if b.deps.CloseWindow != nil {
		keys, err := b.deps.ReviewWindows.KeysByTask(taskID)
		if err != nil {
			slog.Warn("ade: list review windows", "scope", "ade", "task", taskID, "err", err)
		}
		for _, k := range keys {
			b.deps.CloseWindow(k)
		}
	}
	if err := b.deps.ReviewWindows.DeleteByTask(taskID); err != nil {
		slog.Warn("ade: close review windows", "scope", "ade", "task", taskID, "err", err)
	}
}
