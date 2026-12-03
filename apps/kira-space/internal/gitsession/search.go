package gitsession

import (
	"context"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsearch"
)

// Search is search.run's server half: gitsearch.Scan over this walk's rev set (w.spec, not a fresh
// default), so every hit is a row the graph can reveal and ordering identity holds between a loaded
// page and a scan. It runs inside entry.Repo.Read: a bounded one-shot read belongs in the four-slot
// reader pool, unlike logsession's direct-spawn exception (a paused process would hold a slot
// forever; a scan terminates). One in-flight scan per walk: a new call cancels the previous one
// first, the host-side belt to the client's abort-on-supersede brace. searchGen, not a nil-check on
// searchCancel, lets a call's cleanup tell "still current" from "superseded", so an older deferred
// cleanup cannot nil out a newer call's live searchCancel and leave two scans running on one walk.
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
