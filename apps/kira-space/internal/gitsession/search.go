package gitsession

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsearch"
)

// Search runs gitsearch.Scan over this walk's rev set (w.spec) so every hit is a revealable graph row,
// inside entry.Repo.Read (a scan terminates; unlike logsession's direct spawn it cannot hold a slot
// forever). A new call cancels the previous scan. searchGen lets an older deferred cleanup tell it is
// superseded, so it cannot nil a newer call's searchCancel.
func (w *Walk) Search(ctx context.Context, q gitsearch.Query, limit int) (gitsearch.Result, error) {
	matcher, err := gitsearch.Compile(q)
	if err != nil {
		return gitsearch.Result{}, err
	}

	w.mu.Lock()
	if w.disposed {
		w.mu.Unlock()
		return gitsearch.Result{}, ErrRepoNotHeld
	}
	w.ensureFreshLocked()
	spec := w.spec
	if w.searchCancel != nil {
		w.searchCancel()
	}
	scanCtx, cancel := context.WithCancel(ctx)
	w.searchGen++
	myGen := w.searchGen
	w.searchCancel = cancel
	repo := w.entry.Repo
	gitPath := w.gitPath
	dir := walkDir(w.entry.Summary)
	w.mu.Unlock()

	defer func() {
		cancel()
		w.mu.Lock()
		if w.searchGen == myGen {
			w.searchCancel = nil
		}
		w.mu.Unlock()
	}()

	deps := gitsearch.Deps{Runner: repo.Runner(), GitPath: gitPath, Dir: dir}
	var result gitsearch.Result
	err = repo.Read(scanCtx, func(readCtx context.Context) error {
		res, serr := gitsearch.Scan(readCtx, deps, gitsearch.Options{
			Args:    porcelain.LogScanArgs(spec),
			Matcher: matcher,
			Limit:   limit,
		})
		result = res
		return serr
	})
	return result, err
}
