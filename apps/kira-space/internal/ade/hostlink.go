package ade

import (
	"context"
	"fmt"
	"strings"

	"golang.org/x/sync/errgroup"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/repos"
)

type linkPlan struct {
	target adewire.HostLinkTarget
	// refspec is Add's pre-attach fetch; "" when the branch is local or a full fetch covers it.
	refspec string
	// treeLink marks a branch link; Add fetches the remote fully.
	treeLink bool
	exists   bool
	title    string
	hostURL  string
}

// ResolveHostLink names the branch a pasted link points at; no fetch, no ref.
func (b *TaskBoard) ResolveHostLink(ctx context.Context, args adewire.HostLinkArgs) (adewire.HostLinkTarget, error) {
	plan, err := b.resolveHostLink(ctx, args.URL)
	if err != nil {
		return adewire.HostLinkTarget{}, err
	}
	return plan.target, nil
}

// AddHostLink re-resolves, fetches and attaches like AddExistingBranch.
func (b *TaskBoard) AddHostLink(ctx context.Context, args adewire.HostLinkArgs) (adewire.AddExistingBranchResult, error) {
	return b.addHostLink(ctx, args, false)
}

// AddReviewLink attaches a pasted change request's head branch as a review branch.
func (b *TaskBoard) AddReviewLink(ctx context.Context, args adewire.HostLinkArgs) (adewire.AddExistingBranchResult, error) {
	if args.TaskID == "" {
		return adewire.AddExistingBranchResult{}, invalid("taskId is required")
	}
	return b.addHostLink(ctx, args, true)
}

func (b *TaskBoard) addHostLink(ctx context.Context, args adewire.HostLinkArgs, review bool) (adewire.AddExistingBranchResult, error) {
	plan, err := b.resolveHostLink(ctx, args.URL)
	if err != nil {
		return adewire.AddExistingBranchResult{}, err
	}
	if plan.target.OnTaskID != "" {
		return adewire.AddExistingBranchResult{}, repos.ErrBranchOnTask
	}
	if args.TaskID != "" {
		if _, err := b.deps.Tasks.GetTask(args.TaskID); err != nil {
			return adewire.AddExistingBranchResult{}, err
		}
	}
	if plan, err = b.fetchHostLink(ctx, args.URL, plan); err != nil {
		return adewire.AddExistingBranchResult{}, err
	}
	t := plan.target
	var sb model.AdeTaskBranch
	res, err := b.attachExistingBranch(ctx, adewire.AddExistingBranchArgs{CodeRepoID: t.CodeRepoID, Name: t.Branch, TaskID: args.TaskID}, &sb,
		newTaskFields{Title: plan.title, HostURL: plan.hostURL, ForceReview: t.Fork || review})
	if err != nil {
		return res, err
	}
	if sb.Kind != model.AdeBranchKindReview && !t.Fork {
		b.prepareAttached(ctx, sb)
	}
	return res, nil
}

func (b *TaskBoard) fetchHostLink(ctx context.Context, raw string, plan linkPlan) (linkPlan, error) {
	t := plan.target
	// Slot before repoMutex: queued behind another remote op, the fetch waits lock-free.
	ctx, release, err := b.holdRemoteSlot(ctx, t.CodeRepoID)
	if err != nil {
		return plan, err
	}
	defer release()
	mu := b.repoMutex(t.CodeRepoID)
	mu.Lock()
	defer mu.Unlock()
	entry, err := b.openRepo(ctx, t.CodeRepoID)
	if err != nil {
		return plan, err
	}
	run := func(p gitsession.RemoteOpParams) error {
		res, err := b.runRemote(ctx, t.CodeRepoID, entry, p)
		if err != nil {
			return err
		}
		if !res.OK {
			return invalid("%s", res.Error.Message)
		}
		return nil
	}
	if plan.treeLink {
		if err := run(gitsession.RemoteOpParams{Kind: "fetch", Remote: t.Remote}); err != nil {
			return plan, err
		}
		if plan, err = b.resolveHostLink(ctx, raw); err != nil {
			return plan, err
		}
		if !plan.exists {
			return plan, invalid("branch %q not found on %s", plan.target.Branch, t.Remote)
		}
		if plan.target.OnTaskID != "" {
			return plan, repos.ErrBranchOnTask
		}
	}
	if plan.refspec != "" {
		if err := run(gitsession.RemoteOpParams{Kind: "fetch", Remote: plan.target.Remote, Refspecs: []string{plan.refspec}}); err != nil {
			return plan, err
		}
	}
	return plan, nil
}

func (b *TaskBoard) resolveHostLink(ctx context.Context, raw string) (linkPlan, error) {
	if b.deps.Registry == nil || b.deps.Registry.Hosts.Registry == nil {
		return linkPlan{}, invalid("no git host is available")
	}
	reg := b.deps.Registry.Hosts.Registry
	p, bl, link, ok := reg.ParseBranchLink(ctx, raw)
	if !ok {
		if labels := reg.BranchLinkLabels(); labels != "" {
			return linkPlan{}, invalid("paste a %s", labels)
		}
		return linkPlan{}, invalid("no git host is available")
	}
	if link.Issue {
		return linkPlan{}, invalid("An issue link names no branch. Paste its pull request or branch link.")
	}
	repoID, remote, err := b.matchHostRepo(ctx, p, link.Repo)
	if err != nil {
		return linkPlan{}, err
	}
	if repoID == "" {
		return linkPlan{}, invalid("No repo in your workspace has a remote for %s/%s/%s. Add the repo first.", link.Repo.Host, link.Repo.Owner, link.Repo.Name)
	}
	var head githost.ChangeRequestHead
	if link.Number > 0 {
		if head, err = changeRequestHead(ctx, p, bl, link); err != nil {
			return linkPlan{}, err
		}
	}
	entry, err := b.openRepo(ctx, repoID)
	if err != nil {
		return linkPlan{}, err
	}
	inv, err := entry.BranchInventory(ctx)
	if err != nil {
		return linkPlan{}, err
	}
	defaultRemote, _ := entry.DefaultRemote(ctx)
	f := linkFacts{inv: inv, remote: remote, defaultRemote: defaultRemote}
	plan := linkPlan{exists: true, target: adewire.HostLinkTarget{CodeRepoID: repoID, Remote: remote}}
	if link.Number > 0 {
		b.planChangeRequest(&plan, f, bl, link, head)
	} else {
		planTree(&plan, f, link.TreePath)
	}
	if err := b.checkLinkBranch(ctx, entry, &plan); err != nil {
		return plan, err
	}
	return plan, nil
}

type linkFacts struct {
	inv                   []porcelain.InventoryRef
	remote, defaultRemote string
}

func (f linkFacts) hasLocal(name string) bool {
	for _, r := range f.inv {
		if r.Remote == "" && r.Short == name {
			return true
		}
	}
	return false
}

func changeRequestHead(ctx context.Context, p githost.Provider, bl githost.BranchLinks, link githost.BranchLink) (githost.ChangeRequestHead, error) {
	head, st := bl.ChangeRequestHead(ctx, link.Repo, link.Number)
	t := p.Terms()
	switch {
	case st.Gone:
		return head, invalid("%s #%d not found on %s/%s/%s, or your %s account cannot see it",
			t.ChangeRequest, link.Number, link.Repo.Host, link.Repo.Owner, link.Repo.Name, t.Label)
	case !st.OK():
		return head, invalid("%s", st.Reason)
	case head.State == "merged":
		return head, invalid("%s #%d is already merged", t.ChangeRequestShort, link.Number)
	}
	return head, nil
}

// planChangeRequest names the local branch and fetch: a fork lands as <owner>/<head>, or pr-<n> if
// its repo is gone.
func (b *TaskBoard) planChangeRequest(plan *linkPlan, f linkFacts, bl githost.BranchLinks, link githost.BranchLink, head githost.ChangeRequestHead) {
	t := &plan.target
	t.Author = head.Author
	wcr := wireChangeRequest(head.ChangeRequest)
	t.ChangeRequest = &wcr
	sameRepo := head.HeadOwner != "" && strings.EqualFold(head.HeadOwner, link.Repo.Owner)
	t.Fork = !sameRepo
	switch {
	case sameRepo:
		t.Branch = head.HeadRef
	case head.HeadOwner != "":
		t.HeadOwner, t.Branch = head.HeadOwner, head.HeadOwner+"/"+head.HeadRef
	default:
		t.Branch = fmt.Sprintf("pr-%d", head.Number)
	}
	if !f.hasLocal(t.Branch) {
		open := head.State == "open" || head.State == "draft"
		if sameRepo && open && f.remote == f.defaultRemote {
			plan.refspec = "+refs/heads/" + t.Branch + ":refs/remotes/" + f.remote + "/" + t.Branch
		} else {
			plan.refspec = bl.ChangeRequestRef(head.Number) + ":refs/heads/" + t.Branch
		}
	}
	plan.title = head.Title
	if _, ok := b.deps.Registry.Hosts.Registry.ParseLink(head.URL); ok {
		plan.hostURL = head.URL
	}
}

func planTree(plan *linkPlan, f linkFacts, path string) {
	plan.treeLink = true
	plan.target.Branch, plan.exists = pickTreeBranch(f.inv, f.remote, path)
	if name := plan.target.Branch; plan.exists && !f.hasLocal(name) && f.remote != f.defaultRemote {
		plan.refspec = "refs/heads/" + name + ":refs/heads/" + name
	}
}

// checkLinkBranch refuses main and unusable names; reports a live holder.
func (b *TaskBoard) checkLinkBranch(ctx context.Context, entry *gitsession.RepoEntry, plan *linkPlan) error {
	t := &plan.target
	if !t.Fork {
		if ref, _, ok, err := entry.MainRef(ctx); err == nil && ok {
			if mainName, _ := mainDisplay(ref); mainName == t.Branch {
				return invalid("%s is the repo's main branch", t.Branch)
			}
		}
	}
	valid, err := entry.CheckBranchName(ctx, t.Branch)
	if err != nil {
		return err
	}
	if !valid || strings.ContainsAny(t.Branch, ": ") {
		return invalid("%q is not a usable branch name", t.Branch)
	}
	live, err := b.deps.Tasks.BranchesLive()
	if err != nil {
		return err
	}
	for _, br := range live {
		if br.CodeRepoID == t.CodeRepoID && br.Name == t.Branch {
			t.OnTaskID = br.TaskID
		}
	}
	return nil
}

// pickTreeBranch takes the longest path prefix naming a branch; else the whole path, as not
// existing.
func pickTreeBranch(inv []porcelain.InventoryRef, remote, path string) (string, bool) {
	known := map[string]bool{}
	for _, r := range inv {
		if r.Remote == "" || r.Remote == remote {
			known[r.Short] = true
		}
	}
	segs := strings.Split(path, "/")
	for n := len(segs); n > 0; n-- {
		if name := strings.Join(segs[:n], "/"); known[name] {
			return name, true
		}
	}
	return path, false
}

// matchHostRepo finds the first code repo with a remote for the host repo.
func (b *TaskBoard) matchHostRepo(ctx context.Context, p githost.Provider, r githost.Repo) (id, remote string, err error) {
	recs, err := b.deps.CodeRepos.List()
	if err != nil {
		return "", "", err
	}
	remotes := make([]string, len(recs))
	g, gctx := errgroup.WithContext(ctx)
	g.SetLimit(boardFanOut)
	for i, rec := range recs {
		g.Go(func() error {
			entry, err := b.openRepo(gctx, rec.ID)
			if err != nil {
				return nil
			}
			remotes[i], _ = entry.RemoteFor(gctx, p, r)
			return nil
		})
	}
	if err := g.Wait(); err != nil {
		return "", "", err
	}
	for i, name := range remotes {
		if name != "" {
			return recs[i].ID, name, nil
		}
	}
	return "", "", nil
}
