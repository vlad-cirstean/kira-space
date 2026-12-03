package gitsession

import (
	"context"
	"strings"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitops"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
)

// rewrittenPaths reads the paths target's checkout would rewrite; validOpArg guards a leading "-"
// (git diff `--output=<path>`).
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

// PreflightCheckout is preflight.checkout: parallel reads, bare target resolved against a fresh ref
// snapshot, pure classifier.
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

type resolvedCommit struct {
	Sha     string
	Subject string
}

// resolveCommit resolves ref to sha and subject; (nil, nil) when unresolvable or ref starts with
// "-".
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

// isAncestorOrNot runs `merge-base --is-ancestor a b`: exit 1 or 128 is no, not a failure.
func (e *RepoEntry) isAncestorOrNot(ctx context.Context, a, b string) (bool, error) {
	res, err := e.runAllowingExit(ctx, []string{"merge-base", "--is-ancestor", a, b}, 0, 1, 128)
	if err != nil {
		return false, err
	}
	return res.ExitCode == 0, nil
}

// PreflightStashBranch is preflight.stashBranch: re-resolves the stash entry, classifies at its
// base, validates the branch name.
func (e *RepoEntry) PreflightStashBranch(ctx context.Context, sha, branch string) (gitpreflight.StashBranchPreflight, error) {
	entry, err := e.resolveStashEntry(ctx, sha)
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
