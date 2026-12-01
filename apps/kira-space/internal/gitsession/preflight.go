package gitsession

import (
	"context"
	"path/filepath"
	"strings"
	"sync"

	"golang.org/x/sync/errgroup"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitops"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// rewrittenPaths reads T — the paths target's checkout would rewrite (gitops.RewrittenPathsArgs).
//
// target reaches RewrittenPathsArgs as a bare argv token — a leading "-"
// would be read by `git diff`/`git diff-index` as a flag of its own (e.g. `--output=<path>`, an
// arbitrary-file-write primitive) rather than the ref it is meant to be. validOpArg is the same
// guard op.run's prepare* functions already use at their own point of use.
func (e *RepoEntry) rewrittenPaths(ctx context.Context, target string) ([]string, error) {
	if err := validOpArg("target", target); err != nil {
		return nil, err
	}
	recs, err := e.runRecords(ctx, gitops.RewrittenPathsArgs(target))
	if err != nil {
		return nil, err
	}
	out := make([]string, len(recs))
	for i, r := range recs {
		out[i] = string(r)
	}
	return out, nil
}

// PreflightCheckout is preflight.checkout's own orchestration: gather the reads in parallel,
// resolve the wire's bare target against a FRESH ref snapshot (never the cache), call the pure
// classifier. StashAvailable: false; flipping it to true unconditionally, which alone is what turns
// ClassifyCheckout's own "stashAndCarry" route on.
func (e *RepoEntry) PreflightCheckout(ctx context.Context, target, mode string) (gitpreflight.CheckoutPreflight, error) {
	snapshot, err := e.refsSnapshot(ctx)
	if err != nil {
		return gitpreflight.CheckoutPreflight{}, err
	}
	resolved := resolveCheckoutTarget(snapshot, target)

	var statusResult porcelain.StatusResult
	var inProgress *gitpreflight.InProgressOperation
	var rewritten []string
	var statusErr, rewrittenErr error
	var wg sync.WaitGroup
	wg.Add(2)
	go func() {
		defer wg.Done()
		statusResult, inProgress, statusErr = e.statusAndInProgress(ctx)
	}()
	go func() {
		defer wg.Done()
		rewritten, rewrittenErr = e.rewrittenPaths(ctx, resolved.Name)
	}()
	wg.Wait()
	if statusErr != nil {
		return gitpreflight.CheckoutPreflight{}, statusErr
	}
	if rewrittenErr != nil {
		return gitpreflight.CheckoutPreflight{}, rewrittenErr
	}

	return gitpreflight.ClassifyCheckout(gitpreflight.ClassifyCheckoutInput{
		Target:         gitpreflight.CheckoutTarget{Kind: resolved.Kind, Name: resolved.Name},
		Mode:           mode,
		Dirty:          gitpreflight.DirtyPaths(statusResult),
		Rewritten:      rewritten,
		InProgress:     inProgress,
		CheckedOutIn:   resolved.CheckedOutIn,
		StashAvailable: true,
	}), nil
}

// stashPopPrediction runs §7.6's merge-tree pop prediction — ALWAYS with --merge-base=<the stash's
// own base> (probe 2: omitting it makes a genuinely conflicting pop report clean) — against target.
// A small, deliberate duplicate of predictRevert's own merge-tree-plus-parse shape above (queries.go
// is not touched by this phase, §3.14) rather than a shared refactor of an existing function.
func (e *RepoEntry) stashPopPrediction(ctx context.Context, target, stashSha, baseSha string) gitpreflight.RevertPrediction {
	res, err := e.runAllowingExit(ctx, porcelain.MergeTreeArgs(target, stashSha, baseSha), 0, 1)
	if err != nil {
		return gitpreflight.RevertPrediction{Kind: "unknown", Reason: err.Error()}
	}
	pred, err := porcelain.ParseMergeTreeOutput(res.Stdout, res.ExitCode)
	if err != nil {
		return gitpreflight.RevertPrediction{Kind: "unknown", Reason: err.Error()}
	}
	if pred.Kind == "clean" {
		return gitpreflight.RevertPrediction{Kind: "clean"}
	}
	return gitpreflight.RevertPrediction{Kind: "conflicts", Paths: pred.Paths}
}

// resolvedCommit is resolveCommit's own return shape — a commit's canonical sha and subject.
type resolvedCommit struct {
	Sha     string
	Subject string
}

// resolveCommit resolves ref (anything `git show` can resolve — a branch, tag, or bare sha) to its
// canonical sha and subject, or (nil, nil) when ref does not resolve at all — the bad-target
// guard, shared by preflightReset (target existence + display subject) and prepareReset's own
// re-check host-side immediately before the write. Exit 128 is a resolution failure, never a spawn
// error to propagate: `show -s` on an unresolvable ref exits non-zero with real stderr, cleanly
// distinguishable from a genuine spawn failure.
//
// ref reaches ShowMetadataArgs as a bare
// argv token — a leading "-" would let it be read by `git show` as a flag of its own (e.g.
// --output=<path>, an arbitrary-file-write primitive) rather than the rev it is meant to be, and
// none of resolveCommit's four callers (PreflightReset, PreflightCherryPick,
// WorktreeAddPreflight's startPointRef, prepareReset's own re-check) ever ran it through anything
// resembling gitrpc's own validRefArg first. Every one of them already treats "does not resolve" as
// an ordinary, expected outcome — so the minimal fix is to answer exactly that way here too (nil,
// nil), rather than inventing a new error path each of the four would have to separately learn.
func (e *RepoEntry) resolveCommit(ctx context.Context, ref string) (*resolvedCommit, error) {
	if ref == "" || strings.HasPrefix(ref, "-") {
		return nil, nil
	}
	res, err := e.runAllowingExit(ctx, porcelain.ShowMetadataArgs(ref), 0, 128)
	if err != nil {
		return nil, err
	}
	if res.ExitCode == 128 {
		return nil, nil
	}
	parsed, err := porcelain.ParseLogRecordFromRaw(res.Stdout)
	if err != nil {
		return nil, err
	}
	return &resolvedCommit{Sha: parsed.SHA, Subject: parsed.Subject}, nil
}

// PreflightReset is preflight.reset's own orchestration: target may be anything `git
// show` can resolve — a branch, tag, or bare sha — so the first read is resolveCommit, which
// doubles as probe 3's bad-target guard and the source of the canonical sha leaving/gaining/
// leavingCommits are all computed against (never the wire's own possibly-abbreviated target
// string). An unresolved target short-circuits the range reads entirely: there is no commit to
// diff, count, or confirm against, and ClassifyReset's own unknownTarget blocker is what the
// dialog renders instead. Target is passed to ClassifyReset verbatim — never resolved.sha.
func (e *RepoEntry) PreflightReset(ctx context.Context, target, mode string) (gitpreflight.ResetPreflight, error) {
	var statusResult porcelain.StatusResult
	var inProgress *gitpreflight.InProgressOperation
	var resolved *resolvedCommit
	var statusErr, resolveErr error
	var wg sync.WaitGroup
	wg.Add(2)
	go func() {
		defer wg.Done()
		statusResult, inProgress, statusErr = e.statusAndInProgress(ctx)
	}()
	go func() {
		defer wg.Done()
		resolved, resolveErr = e.resolveCommit(ctx, target)
	}()
	wg.Wait()
	if statusErr != nil {
		return gitpreflight.ResetPreflight{}, statusErr
	}
	if resolveErr != nil {
		return gitpreflight.ResetPreflight{}, resolveErr
	}

	head := headStateFromStatusBranch(statusResult.Branch)
	var branch *string
	if head.Kind == "branch" {
		name := head.Name
		branch = &name
	}
	dirty := gitpreflight.DirtySplit(statusResult)
	stagedNew := gitpreflight.StagedNewPaths(statusResult)

	if resolved == nil {
		return gitpreflight.ClassifyReset(gitpreflight.ClassifyResetInput{
			Target: target, TargetSubject: "", Mode: mode,
			CurrentHead: statusResult.Branch.OID, Branch: branch,
			Leaving: 0, Gaining: 0, LeavingCommits: []gitpreflight.ResetLeavingCommit{}, LeavingTruncated: false,
			Dirty: dirty, StagedNew: stagedNew, InProgress: inProgress, TargetResolves: false,
		}), nil
	}

	// Probe 4: `<target>...HEAD` — right is only-reachable-from-HEAD (what resetting to target
	// leaves behind), left is only-reachable-from-target (what it would additionally gain on a
	// diverged target).
	countRaw, err := e.runOne(ctx, porcelain.LeftRightCountArgs(resolved.Sha, "HEAD"))
	if err != nil {
		return gitpreflight.ResetPreflight{}, err
	}
	gaining, leaving, err := porcelain.ParseLeftRightCount(countRaw)
	if err != nil {
		return gitpreflight.ResetPreflight{}, err
	}

	leavingCommits := []gitpreflight.ResetLeavingCommit{}
	leavingTruncated := false
	if leaving > 0 {
		subjectsRaw, err := e.runOne(ctx, porcelain.RangeSubjectsArgs(resolved.Sha, "HEAD", porcelain.ResetLeavingCommitsCap))
		if err != nil {
			return gitpreflight.ResetPreflight{}, err
		}
		commits, truncated, err := porcelain.ParseRangeSubjects(subjectsRaw, porcelain.ResetLeavingCommitsCap)
		if err != nil {
			return gitpreflight.ResetPreflight{}, err
		}
		for _, c := range commits {
			leavingCommits = append(leavingCommits, gitpreflight.ResetLeavingCommit{Sha: c.Sha, Subject: c.Subject})
		}
		leavingTruncated = truncated
	}

	return gitpreflight.ClassifyReset(gitpreflight.ClassifyResetInput{
		Target: target, TargetSubject: resolved.Subject, Mode: mode,
		CurrentHead: statusResult.Branch.OID, Branch: branch,
		Leaving: leaving, Gaining: gaining,
		LeavingCommits: leavingCommits, LeavingTruncated: leavingTruncated,
		Dirty: dirty, StagedNew: stagedNew, InProgress: inProgress, TargetResolves: true,
	}), nil
}

// isAncestorOrNot runs `merge-base --is-ancestor a b` — exit 0 yes, exit 1 or 128 (a genuinely
// unresolvable ref, which cannot reach preflightCherryPick's own alreadyApplied read from a normal
// graph-row sha, but this read must not itself become a hard failure over one) no.
func (e *RepoEntry) isAncestorOrNot(ctx context.Context, a, b string) (bool, error) {
	res, err := e.runAllowingExit(ctx, []string{"merge-base", "--is-ancestor", a, b}, 0, 1, 128)
	if err != nil {
		return false, err
	}
	return res.ExitCode == 0, nil
}

// PreflightStashPop is preflight.stashPop's own orchestration: re-resolves the stash
// entry fresh (resolveStashEntryScoped's own doc comment), gathers stashPaths (stash.show's own
// name-status), stashUntrackedPaths (an ls-tree over the untracked helper commit, when one exists),
// dirty/inProgress and the filesystem-stat existingUntrackedPaths, plus the merge-tree
// prediction against targetSha (defaulting to HEAD — the `stashAndCarry` route's own use of a
// non-HEAD target, per the contract's own doc comment on preflight.stashPop's targetSha param) —
// then calls the pure classifier. Scope ("" or "stack" for the ordinary stack, "global"
// for the bucket) only changes how entry is resolved — everything downstream (ClassifyStashPop,
// stashPopPrediction, the untracked-collision os.Stat loop) takes a porcelain.StashEntry and does
// not care where it came from.
// resolveStashPopTarget resolves PreflightStashPop's own targetSha param: a client-supplied value
// (validated — it reaches MergeTreeArgs as a bare argv token) or, absent
// one, a fresh `rev-parse HEAD`. Split out of PreflightStashPop itself to keep that function's own
// cognitive complexity under the linter's threshold.
func (e *RepoEntry) resolveStashPopTarget(ctx context.Context, targetSha *string) (string, error) {
	if targetSha == nil {
		raw, err := e.runOne(ctx, []string{"rev-parse", "HEAD"})
		if err != nil {
			return "", err
		}
		return strings.TrimSpace(string(raw)), nil
	}
	if err := validOpArg("targetSha", *targetSha); err != nil {
		return "", err
	}
	return *targetSha, nil
}

func (e *RepoEntry) PreflightStashPop(ctx context.Context, sha string, targetSha *string, scope string) (gitpreflight.StashPopPreflight, error) {
	entry, err := e.resolveStashEntryScoped(ctx, sha, scope)
	if err != nil {
		return gitpreflight.StashPopPreflight{}, err
	}

	target, err := e.resolveStashPopTarget(ctx, targetSha)
	if err != nil {
		return gitpreflight.StashPopPreflight{}, err
	}

	var (
		statusResult   porcelain.StatusResult
		inProgress     *gitpreflight.InProgressOperation
		stashPaths     []string
		untrackedPaths []string
		g              errgroup.Group
	)
	g.Go(func() error {
		var serr error
		statusResult, inProgress, serr = e.statusAndInProgress(ctx)
		return serr
	})
	g.Go(func() error {
		changes, rerr := e.fileChanges(ctx, porcelain.NameStatusArgs(&entry.BaseSha, entry.Sha))
		if rerr != nil {
			return rerr
		}
		stashPaths = make([]string, len(changes))
		for i, c := range changes {
			stashPaths[i] = c.Path
		}
		return nil
	})
	if entry.UntrackedSha != nil {
		g.Go(func() error {
			var uerr error
			untrackedPaths, uerr = e.stashUntrackedPaths(ctx, *entry.UntrackedSha)
			return uerr
		})
	}
	if err := g.Wait(); err != nil {
		return gitpreflight.StashPopPreflight{}, err
	}

	// D4: a real filesystem stat per untracked path — never a git spawn (probe 3: an ignored file,
	// or one status elides, still collides; default `status` output omits ignored paths by design).
	existingUntrackedPaths := []string{}
	root := repoWorkingDir(e.Summary)
	for _, p := range untrackedPaths {
		if _, statErr := fileservice.Host().Stat(filepath.Join(root, p)); statErr == nil {
			existingUntrackedPaths = append(existingUntrackedPaths, p)
		}
	}

	prediction := e.stashPopPrediction(ctx, target, entry.Sha, entry.BaseSha)

	if stashPaths == nil {
		stashPaths = []string{}
	}
	if untrackedPaths == nil {
		untrackedPaths = []string{}
	}

	return gitpreflight.ClassifyStashPop(gitpreflight.ClassifyStashPopInput{
		Stash: entry, TargetSha: target, Prediction: prediction,
		StashPaths: stashPaths, StashUntrackedPaths: untrackedPaths,
		Dirty: gitpreflight.DirtyPaths(statusResult), ExistingUntrackedPaths: existingUntrackedPaths,
		InProgress: inProgress,
	}), nil
}

// PreflightStashBranch is preflight.stashBranch's own orchestration: re-resolves the
// stash entry fresh, then reuses the PreflightCheckout-shaped classification path at the stash's
// own base as the target ("no pop prediction — clean by construction", so this reuses
// ClassifyCheckout, never ClassifyStashPop), plus the branch-name validation ClassifyStashBranch
// itself performs. Scope-aware via resolveStashEntryScoped, same one-line change as
// PreflightStashPop above.
func (e *RepoEntry) PreflightStashBranch(ctx context.Context, sha, branch, scope string) (gitpreflight.StashBranchPreflight, error) {
	entry, err := e.resolveStashEntryScoped(ctx, sha, scope)
	if err != nil {
		return gitpreflight.StashBranchPreflight{}, err
	}

	snapshot, err := e.refsSnapshot(ctx)
	if err != nil {
		return gitpreflight.StashBranchPreflight{}, err
	}
	existingBranchNames := make(map[string]bool, len(snapshot.Branches))
	for _, b := range snapshot.Branches {
		existingBranchNames[b.ShortName] = true
	}

	var statusResult porcelain.StatusResult
	var inProgress *gitpreflight.InProgressOperation
	var rewritten []string
	var statusErr, rewrittenErr error
	var wg sync.WaitGroup
	wg.Add(2)
	go func() {
		defer wg.Done()
		statusResult, inProgress, statusErr = e.statusAndInProgress(ctx)
	}()
	go func() {
		defer wg.Done()
		rewritten, rewrittenErr = e.rewrittenPaths(ctx, entry.BaseSha)
	}()
	wg.Wait()
	if statusErr != nil {
		return gitpreflight.StashBranchPreflight{}, statusErr
	}
	if rewrittenErr != nil {
		return gitpreflight.StashBranchPreflight{}, rewrittenErr
	}

	checkout := gitpreflight.ClassifyCheckout(gitpreflight.ClassifyCheckoutInput{
		Target:         gitpreflight.CheckoutTarget{Kind: "sha", Name: entry.BaseSha},
		Mode:           "switch",
		Dirty:          gitpreflight.DirtyPaths(statusResult),
		Rewritten:      rewritten,
		InProgress:     inProgress,
		StashAvailable: true,
	})

	return gitpreflight.ClassifyStashBranch(gitpreflight.ClassifyStashBranchInput{
		Name: branch, ExistingBranchNames: existingBranchNames, Checkout: checkout,
	}), nil
}
