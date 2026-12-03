package gitsession

import (
	"context"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitops"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpreflight"
)

// headStateFromStatusBranch derives HEAD state from status --branch's header, saving a rev-parse
// spawn.
func headStateFromStatusBranch(b porcelain.StatusBranchInfo) gitclient.HeadState {
	return gitclient.HeadState(gitpreflight.HeadStateFromBranch(b))
}

// statusAndInProgress joins ParseStatus, ReadInProgressStateFiles and ClassifyInProgress, so every
// caller pays one status spawn and agrees on "in progress".
func (e *RepoEntry) statusAndInProgress(ctx context.Context) (porcelain.StatusResult, *gitpreflight.InProgressOperation, error) {
	var statusResult porcelain.StatusResult
	var stateFiles gitpreflight.InProgressStateFiles
	var statusErr error

	// Read before the spawns (see cacheGeneration); setHead is skipped too: a stale head is the
	// same hazard.
	gen := e.cacheGeneration()

	var wg sync.WaitGroup
	wg.Add(2)
	go func() {
		defer wg.Done()
		recs, err := e.runRecords(ctx, porcelain.StatusArgs())
		if err != nil {
			statusErr = err
			return
		}
		statusResult, statusErr = porcelain.ParseStatus(recs)
	}()
	go func() {
		defer wg.Done()
		// A plain filesystem read: no read-pool slot, no serialization against Write.
		stateFiles = gitops.ReadInProgressStateFiles(e.Summary.GitDir)
	}()
	wg.Wait()
	if statusErr != nil {
		return porcelain.StatusResult{}, nil, statusErr
	}

	inProgress := gitpreflight.ClassifyInProgress(stateFiles, gitpreflight.UnmergedPaths(statusResult))
	if e.cacheGeneration() == gen {
		e.setHead(headStateFromStatusBranch(statusResult.Branch))
	}
	return statusResult, inProgress, nil
}

// Status is status.get: the wire-shaped, display-capped summary; preflight verdicts use the full
// uncapped set.
func (e *RepoEntry) Status(ctx context.Context) (gitpreflight.StatusSummary, error) {
	statusResult, inProgress, err := e.statusAndInProgress(ctx)
	if err != nil {
		return gitpreflight.StatusSummary{}, err
	}
	summary := gitpreflight.SummarizeStatus(statusResult, inProgress)
	summary.AutoFetch = e.autoFetchStatus()
	if len(summary.DirtyPaths) > gitpreflight.DirtyPathsDisplayCap {
		summary.DirtyPaths = summary.DirtyPaths[:gitpreflight.DirtyPathsDisplayCap]
		summary.DirtyTruncated = true
	}
	return summary, nil
}
