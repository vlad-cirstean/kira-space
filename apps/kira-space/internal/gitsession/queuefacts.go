package gitsession

import (
	"context"
	"io"
	"path/filepath"
	"sort"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitops"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// Seam for the git reads internal/ade's facts engine needs: ade never builds git argv, and reads
// use this entry's runner and caches.

// BranchInventory is the queue Snapshot's first read: every local and remote-tracking branch,
// newest first.
func (e *RepoEntry) BranchInventory(ctx context.Context) ([]porcelain.InventoryRef, error) {
	raw, err := e.runOne(ctx, porcelain.InventoryArgs())
	if err != nil {
		return nil, err
	}
	refs, err := porcelain.ParseInventory(raw)
	if err != nil {
		return nil, err
	}
	return refs, e.fillRebasingWorktrees(ctx, refs)
}

// BranchList is every local and remote-tracking branch, newest first, from one lean spawn kept
// until refs change. Rows are shared: callers never mutate them.
func (e *RepoEntry) BranchList(ctx context.Context) ([]porcelain.BranchListRow, error) {
	if cached, ok := e.branchList.get(); ok {
		return cached, nil
	}
	// Read before the spawn so a mid-flight ref change's drop is not clobbered by this stale
	// result.
	gen := e.cacheGeneration()
	raw, err := e.runOne(ctx, porcelain.BranchListArgs())
	if err != nil {
		return nil, err
	}
	rows, err := porcelain.ParseBranchList(raw)
	if err != nil {
		return nil, err
	}
	if e.cacheGeneration() == gen {
		e.branchList.set(rows)
	}
	return rows, nil
}

// BranchCreatedFrom is the start point git recorded when it created the local branch; false when
// unknown (no reflog, expired, branch gone).
func (e *RepoEntry) BranchCreatedFrom(ctx context.Context, branch string) (string, bool) {
	res, err := e.runAllowingExit(ctx, porcelain.CreatedFromArgs(branch), 0, 128)
	if err != nil || res.ExitCode != 0 {
		return "", false
	}
	return porcelain.ParseCreatedFrom(res.Stdout)
}

// RefSnapshot is the passive reconcile's read: lean ref rows plus the worktree records, one spawn
// each, never cached. A branch checked out in a worktree has WorktreePath set; rebasing
// (detached) worktrees are folded in like BranchInventory.
func (e *RepoEntry) RefSnapshot(ctx context.Context) ([]porcelain.InventoryRef, []porcelain.WorktreeRecord, error) {
	records, err := e.rawWorktreeList(ctx)
	if err != nil {
		return nil, nil, err
	}
	raw, err := e.runOne(ctx, porcelain.SnapshotArgs())
	if err != nil {
		return nil, nil, err
	}
	refs, err := porcelain.ParseSnapshot(raw)
	if err != nil {
		return nil, nil, err
	}
	fillRebasingFrom(records, refs)
	return refs, records, nil
}

// fillRebasingWorktrees sets the worktree of a branch being rebased: it is detached, so
// for-each-ref misses it.
func (e *RepoEntry) fillRebasingWorktrees(ctx context.Context, refs []porcelain.InventoryRef) error {
	records, err := e.rawWorktreeList(ctx)
	if err != nil {
		return err
	}
	fillRebasingFrom(records, refs)
	return nil
}

func fillRebasingFrom(records []porcelain.WorktreeRecord, refs []porcelain.InventoryRef) {
	rebasing := map[string]string{}
	for _, r := range records {
		if !r.Detached {
			continue
		}
		if name := rebaseHeadName(worktreeGitDir(r.Path)); name != "" {
			rebasing[name] = r.Path
		}
	}
	for i := range refs {
		if path, ok := rebasing[refs[i].Ref]; ok && refs[i].WorktreePath == "" {
			refs[i].WorktreePath = path
		}
	}
}

func rebaseHeadName(gitDir string) string {
	if gitDir == "" {
		return ""
	}
	for _, dir := range []string{"rebase-merge", "rebase-apply"} {
		if raw, _, err := fileservice.Host().Read(filepath.Join(gitDir, dir, "head-name"), 0); err == nil {
			return strings.TrimSpace(string(raw))
		}
	}
	return ""
}

// MainRef is origin/HEAD's target if it resolves, else the first resolving ReviewBaseCandidates
// entry, else ok=false.
func (e *RepoEntry) MainRef(ctx context.Context) (ref, tip string, ok bool, err error) {
	snapshot, err := e.Refs(ctx)
	if err != nil {
		return "", "", false, err
	}
	return e.mainRefIn(ctx, func(short string) (string, string, bool) {
		r, found := findBranchRef(snapshot, short)
		return r.Refname, r.ObjectID, found
	})
}

// MainRefIn is MainRef over the lean inventory: no refs snapshot, so a reconcile pass after a ref
// move spawns nothing extra.
func (e *RepoEntry) MainRefIn(ctx context.Context, inv []porcelain.InventoryRef) (ref, tip string, ok bool, err error) {
	return e.mainRefIn(ctx, func(short string) (string, string, bool) {
		for _, r := range inv {
			if r.Remote == "" && r.Short == short {
				return r.Ref, r.Tip, true
			}
		}
		for _, r := range inv {
			if r.Remote != "" && r.Remote+"/"+r.Short == short {
				return r.Ref, r.Tip, true
			}
		}
		return "", "", false
	})
}

// MainRefFromList is MainRef over the lean branch list: no refs snapshot, so no tip.
func (e *RepoEntry) MainRefFromList(ctx context.Context, rows []porcelain.BranchListRow) (ref string, ok bool, err error) {
	ref, _, ok, err = e.mainRefIn(ctx, func(short string) (string, string, bool) {
		for _, r := range rows {
			if r.Remote == "" && r.Short == short {
				return r.Ref, "", true
			}
		}
		for _, r := range rows {
			if r.Remote != "" && r.Remote+"/"+r.Short == short {
				return r.Ref, "", true
			}
		}
		return "", "", false
	})
	return ref, ok, err
}

// mainRefIn is MainRef's one rule over any source: find resolves a short name (`main` local first,
// `origin/main` remote) to its refname and tip.
func (e *RepoEntry) mainRefIn(ctx context.Context, find func(short string) (refname, tip string, ok bool)) (ref, tip string, ok bool, err error) {
	oh, err := e.originHead(ctx)
	if err != nil {
		return "", "", false, err
	}
	if oh != "" {
		if r, t, found := find(oh); found {
			return r, t, true, nil
		}
	}

	candidates := e.RepoSettings().ReviewBaseCandidates
	if len(candidates) == 0 {
		candidates = gitreview.DefaultBaseCandidates
	}
	remote, hasRemote := e.pickAutoFetchRemote(ctx)
	for _, c := range candidates {
		if hasRemote {
			if r, t, found := find(remote + "/" + c); found {
				return r, t, true, nil
			}
		}
		if r, t, found := find(c); found {
			return r, t, true, nil
		}
	}
	return "", "", false, nil
}

// DefaultRemote is pickAutoFetchRemote's rule: origin if present, else the sole remote, else false.
func (e *RepoEntry) DefaultRemote(ctx context.Context) (string, bool) {
	return e.pickAutoFetchRemote(ctx)
}

// AheadBehind is `rev-list --left-right --count <left>...<right>`: commits only on left (ahead),
// only on right (behind).
func (e *RepoEntry) AheadBehind(ctx context.Context, left, right string) (ahead, behind int, err error) {
	out, err := e.runOne(ctx, gitops.AheadBehindArgs(left, right))
	if err != nil {
		return 0, 0, err
	}
	return porcelain.ParseLeftRightCount(out)
}

// RangeChanges is a branch's per-file line counts since it diverged from base: PR-shaped, from the
// merge base, not `base..tip`.
func (e *RepoEntry) RangeChanges(ctx context.Context, base, tip string) ([]porcelain.NumstatEntry, error) {
	from := base
	if sha, ok, err := e.mergeBase(ctx, base, tip); err != nil {
		return nil, err
	} else if ok {
		from = sha
	}
	recs, err := e.runRecords(ctx, porcelain.RangeNumstatArgs(&from, tip))
	if err != nil {
		return nil, err
	}
	return porcelain.ParseNumstatRecords(recs)
}

// Ancestors reports which of among are ancestors of tip (`for-each-ref --merged=<tip>`).
func (e *RepoEntry) Ancestors(ctx context.Context, tip string, among []string) ([]string, error) {
	if len(among) == 0 {
		return nil, nil
	}
	args := append([]string{"for-each-ref", "--format=%(refname)", "--merged=" + tip}, among...)
	raw, err := e.runOne(ctx, args)
	if err != nil {
		return nil, err
	}
	text := strings.TrimSuffix(string(raw), "\n")
	if text == "" {
		return nil, nil
	}
	return strings.Split(text, "\n"), nil
}

// MergeTreeConflicts predicts a three-way merge via `merge-tree --write-tree`; no merge base is a
// clean prediction.
func (e *RepoEntry) MergeTreeConflicts(ctx context.Context, a, b string) (porcelain.MergePrediction, error) {
	base, ok, err := e.mergeBase(ctx, a, b)
	if err != nil {
		return porcelain.MergePrediction{}, err
	}
	if !ok {
		return porcelain.MergePrediction{Kind: "clean"}, nil
	}
	res, err := e.runAllowingExit(ctx, porcelain.MergeTreeArgs(a, b, base), 0, 1)
	if err != nil {
		return porcelain.MergePrediction{}, err
	}
	return porcelain.ParseMergeTreeOutput(res.Stdout, res.ExitCode)
}

// WorktreeStatus is a worktree's dirty entries, parsed in full.
func (e *RepoEntry) WorktreeStatus(ctx context.Context, dir string) ([]porcelain.StatusEntry, error) {
	var out porcelain.StatusResult
	err := e.Repo.Read(ctx, func(ctx context.Context) (rerr error) {
		out, rerr = e.statusCore(ctx, dir)
		return rerr
	})
	return out.Entries, err
}

// statusCore is WorktreeStatus without the read gate, for a caller already holding the write gate.
func (e *RepoEntry) statusCore(ctx context.Context, dir string) (porcelain.StatusResult, error) {
	raw, err := e.readIn(ctx, dir, porcelain.StatusArgs())
	if err != nil {
		return porcelain.StatusResult{}, err
	}
	recs, err := allRecords(raw)
	if err != nil {
		return porcelain.StatusResult{}, err
	}
	return porcelain.ParseStatus(recs)
}

// ConfigValue is `git config --get <key>`; exit 1 (unset) is the common case.
func (e *RepoEntry) ConfigValue(ctx context.Context, key string) (string, error) {
	return metaGet(e.meta, "config:"+key, func() (string, error) {
		res, err := e.runAllowingExit(ctx, []string{"config", "--get", key}, 0, 1)
		if err != nil {
			return "", err
		}
		if res.ExitCode != 0 {
			return "", nil
		}
		return strings.TrimSpace(string(res.Stdout)), nil
	})
}

// IsAncestor reports whether a is reachable from b; an unresolvable ref reads as false.
func (e *RepoEntry) IsAncestor(ctx context.Context, a, b string) (bool, error) {
	return e.isAncestorOrNot(ctx, a, b)
}

func (e *RepoEntry) CountRange(ctx context.Context, base, tip string) (int, error) {
	return e.countRange(ctx, base, tip)
}

// Cherry runs `git cherry <upstream> <head> <limit>`: plus counts commits with no equivalent patch
// upstream.
func (e *RepoEntry) Cherry(ctx context.Context, upstream, head, limit string) (plus, minus int, err error) {
	out, err := e.runOne(ctx, porcelain.CherryArgs(upstream, head, limit))
	if err != nil {
		return 0, 0, err
	}
	plus, minus = porcelain.ParseCherry(out)
	return plus, minus, nil
}

// DiffPatchID is the patch id of the PR-shaped diff base...tip; "" when empty.
func (e *RepoEntry) DiffPatchID(ctx context.Context, base, tip string) (string, error) {
	ids, err := e.pipePatchID(ctx, porcelain.ThreeDotDiffArgs(base, tip))
	if err != nil || len(ids) == 0 {
		return "", err
	}
	return ids[0], nil
}

func (e *RepoEntry) RecentPatchIDs(ctx context.Context, ref string, n int) ([]string, error) {
	return e.pipePatchID(ctx, porcelain.LogPatchArgs(ref, n))
}

// pipePatchID streams a patch-producing read into `git patch-id --stable`; read-only.
func (e *RepoEntry) pipePatchID(ctx context.Context, producer []string) ([]string, error) {
	var ids []string
	err := e.Repo.Read(ctx, func(ctx context.Context) error {
		runner, gitPath, dir := e.Repo.Runner(), e.Repo.GitPath(), repoWorkingDir(e.Summary)
		src, err := runner.Start(ctx, gitPath, gitclient.Spec{Dir: dir, Args: producer, ReadOnly: true})
		if err != nil {
			return err
		}
		defer src.Close() //nolint:errcheck
		sink, err := runner.Start(ctx, gitPath, gitclient.Spec{Dir: dir, Args: porcelain.PatchIDArgs(), ReadOnly: true, Stdin: true})
		if err != nil {
			return err
		}
		defer sink.Close() //nolint:errcheck
		go func() {
			_, _ = io.Copy(sink.Stdin(), src.Stdout())
			_ = sink.Stdin().Close()
		}()
		out, rerr := io.ReadAll(sink.Stdout())
		sinkRes, werr := sink.Wait()
		if rerr != nil {
			return rerr
		}
		if werr != nil {
			return werr
		}
		if cerr := gitclient.Classify(ctx, porcelain.PatchIDArgs(), sinkRes, nil); cerr != nil {
			return cerr
		}
		srcRes, werr := src.Wait()
		if werr != nil {
			return werr
		}
		if cerr := gitclient.Classify(ctx, producer, srcRes, nil); cerr != nil {
			return cerr
		}
		ids = porcelain.ParsePatchIDs(out)
		return nil
	})
	return ids, err
}

// ResolveCommit resolves an abbreviated sha to its full id; ok is false when this clone lacks it.
func (e *RepoEntry) ResolveCommit(ctx context.Context, sha string) (full string, ok bool, err error) {
	res, err := e.runAllowingExit(ctx, []string{"rev-parse", "--verify", "--quiet", sha + "^{commit}"}, 0, 1)
	if err != nil {
		return "", false, err
	}
	if res.ExitCode != 0 {
		return "", false, nil
	}
	return strings.TrimSpace(string(res.Stdout)), true, nil
}

func (e *RepoEntry) Remotes(ctx context.Context) ([]string, error) {
	raw, err := e.runOne(ctx, gitops.RemotesArgs())
	if err != nil {
		return nil, err
	}
	return strings.Fields(string(raw)), nil
}

// RemoteNames is the remotes with a URL, origin first, cached until refsChanged.
func (e *RepoEntry) RemoteNames(ctx context.Context) []string {
	list := e.remoteURLList(ctx)
	out := make([]string, len(list))
	for i, ru := range list {
		out[i] = ru.name
	}
	return out
}

// RemoteFor names the remote whose URL points at host repo r under provider p, origin first; false
// when none matches.
func (e *RepoEntry) RemoteFor(ctx context.Context, p githost.Provider, r githost.Repo) (string, bool) {
	if s := e.hostSetting(); s == githost.SettingOff || (s != "" && s != githost.SettingAuto && s != p.ID()) {
		return "", false
	}
	for _, ru := range e.remoteURLList(ctx) {
		got, ok := p.ParseRemote(ru.url)
		if ok && strings.EqualFold(got.Host, r.Host) && strings.EqualFold(got.Owner, r.Owner) && strings.EqualFold(got.Name, r.Name) {
			return ru.name, true
		}
	}
	return "", false
}

type remoteURL struct{ name, url string }

// remoteURLList is every remote's URL, origin first, cached until refsChanged: a link resolve asks
// every repo.
func (e *RepoEntry) remoteURLList(ctx context.Context) []remoteURL {
	e.host.mu.Lock()
	if e.host.remoteURLsValid {
		list := e.host.remoteURLs
		e.host.mu.Unlock()
		return list
	}
	gen, staleAt := e.host.gen, e.host.refsStaleAt
	e.host.mu.Unlock()

	names, err := e.Remotes(ctx)
	if err != nil {
		return nil
	}
	sort.SliceStable(names, func(i, j int) bool { return names[i] == "origin" && names[j] != "origin" })
	list := make([]remoteURL, 0, len(names))
	for _, name := range names {
		res, err := e.runAllowingExit(ctx, gitops.RemoteGetURLArgs(name), 0, 128)
		if err != nil || res.ExitCode != 0 {
			continue
		}
		list = append(list, remoteURL{name, strings.TrimSpace(string(res.Stdout))})
	}
	if ctx.Err() != nil {
		return list
	}
	e.host.mu.Lock()
	if e.host.gen == gen && e.host.refsStaleAt.Equal(staleAt) {
		e.host.remoteURLs, e.host.remoteURLsValid = list, true
	}
	e.host.mu.Unlock()
	return list
}

func (e *RepoEntry) CheckBranchName(ctx context.Context, name string) (bool, error) {
	if name == "" || strings.HasPrefix(name, "-") {
		return false, nil
	}
	res, err := e.runAllowingExit(ctx, gitops.CheckRefFormatBranchArgs(name), 0, 128)
	if err != nil {
		return false, err
	}
	return res.ExitCode == 0, nil
}

func (e *RepoEntry) WorktreeHeadRef(ctx context.Context, dir string) (string, error) {
	raw, err := e.runOneInDir(ctx, dir, gitops.HeadRefArgs())
	return strings.TrimSpace(string(raw)), err
}
