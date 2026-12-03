package gitrpc

import (
	"context"
	"encoding/json"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/logsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpath"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitstore"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

const ChunkRows = 500

// walkSpecFrom resolves entry's stored kiraSpace.graph.* settings (schema defaults when nil or
// unset) into a WalkSpec and page size.
func walkSpecFrom(entry *gitsession.RepoEntry) (porcelain.WalkSpec, int) {
	return porcelain.WalkSpec{Scope: repoGraphScope(entry), ExcludeStash: excludeStashFor(entry)}, pageSizeFrom(entry)
}

// excludeStashFor reads the stored "off" half of kiraSpace.stash.showInGraph server-side; a nil
// entry reads false.
func excludeStashFor(entry *gitsession.RepoEntry) bool {
	if entry == nil {
		return false
	}
	return !entry.RepoSettings().StashShowInGraph
}

func pageSizeFrom(entry *gitsession.RepoEntry) int {
	if entry != nil {
		if stored := entry.RepoSettings().GraphPageSize; stored > 0 {
			return stored
		}
	}
	return logsession.DefaultPageSize
}

// repoGraphScope is walkSpecFrom's scope default: "all" for a nil entry or when the repo never
// stored a scope.
func repoGraphScope(entry *gitsession.RepoEntry) string {
	if entry != nil {
		if stored := entry.RepoSettings().GraphScope; stored != "" {
			return stored
		}
	}
	return "all"
}

// rangedWalkSpecFrom validates rng's base and branch and returns the ranged WalkSpec, with Scope
// empty and IncludeStash false.
func rangedWalkSpecFrom(rng *CommitRangeParams) (porcelain.WalkSpec, error) {
	if err := validRefArg("range.base", rng.Base); err != nil {
		return porcelain.WalkSpec{}, err
	}
	if err := validRefArg("range.branch", rng.Branch); err != nil {
		return porcelain.WalkSpec{}, err
	}
	return porcelain.WalkSpec{Range: &porcelain.RangeSpec{Base: rng.Base, Branch: rng.Branch}}, nil
}

// graph.status, loadMore, refresh and stream keep hand-rolled dispatch: they tolerate an unheld
// repo, which handleRepoCall's entryFor gate would reject.
func (r *Router) handleGraphStatus(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	var p GraphStatusParams
	if err := json.Unmarshal(params, &p); err != nil {
		return nil, ipcerr.Contract("gitrpc: graph.status: invalid params")
	}
	if err := requireNonEmpty("graph.status", "repoId", p.RepoID); err != nil {
		return nil, err
	}
	// Conn's maps are keyed by the NFC RepoID, so a decomposed non-ASCII repoId would fail
	// ErrRepoNotHeld here unlike entryFor.
	p.RepoID = gitpath.CleanNFC(p.RepoID)

	if p.Range != nil {
		if _, err := rangedWalkSpecFrom(p.Range); err != nil {
			return nil, err
		}
		w, ok := c.ReviewWalkFor(p.RepoID)
		if !ok {
			return GraphStatusResult{}, nil
		}
		loaded, remaining, exhausted, err := w.Status(ctx)
		if err != nil {
			return nil, mapGitError(err)
		}
		return GraphStatusResult{Loaded: loaded, Remaining: remaining, Exhausted: exhausted}, nil
	}

	w, ok := c.WalkFor(p.RepoID)
	if !ok {
		return GraphStatusResult{}, nil
	}
	loaded, remaining, exhausted, err := w.Status(ctx)
	if err != nil {
		return nil, mapGitError(err)
	}
	return GraphStatusResult{Loaded: loaded, Remaining: remaining, Exhausted: exhausted}, nil
}

func (r *Router) handleGraphLoadMore(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	var p GraphLoadMoreParams
	if err := json.Unmarshal(params, &p); err != nil {
		return nil, ipcerr.Contract("gitrpc: graph.loadMore: invalid params")
	}
	if err := requireNonEmpty("graph.loadMore", "repoId", p.RepoID); err != nil {
		return nil, err
	}
	p.RepoID = gitpath.CleanNFC(p.RepoID)

	status := r.deps.Discovery.Status(ctx, gitPathFrom(r.deps.Registry))
	if status.Kind != "ok" {
		return nil, ipcerr.T(ipcerr.CodeGitUnavailable, "backend.space.gitrpc.gitUnavailable.body", nil)
	}

	spec, pageSize, precomputedTotal, err := resolveWalkRequest(c, p.RepoID, p.Range)
	if err != nil {
		return nil, err
	}
	w, err := c.Walk(p.RepoID, status.Path, spec, pageSize, precomputedTotal)
	if err != nil {
		return nil, mapGitError(err)
	}

	pages := 1
	if p.Pages != nil && *p.Pages > 0 {
		pages = *p.Pages
	}
	started, err := w.ReadPage(ctx, pages)
	if err != nil {
		return nil, mapGitError(err)
	}
	return GraphLoadMoreResult{Started: started}, nil
}

func (r *Router) handleGraphRefresh(_ context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	var p GraphRefreshParams
	if err := json.Unmarshal(params, &p); err != nil {
		return nil, ipcerr.Contract("gitrpc: graph.refresh: invalid params")
	}
	if err := requireNonEmpty("graph.refresh", "repoId", p.RepoID); err != nil {
		return nil, err
	}
	p.RepoID = gitpath.CleanNFC(p.RepoID)

	w, ok := c.WalkFor(p.RepoID)
	if !ok {
		return GraphRefreshResult{Restarted: false}, nil
	}
	w.MarkRefresh()
	return GraphRefreshResult{Restarted: true}, nil
}

// resolveWalkRequest resolves range versus scope for loadMore and stream: a `range` validates refs,
// else stored scope and pageSize apply.
func resolveWalkRequest(c *gitsession.Conn, repoID string, rng *CommitRangeParams) (porcelain.WalkSpec, int, *int, error) {
	entry, _ := c.Entry(gitpath.CleanNFC(repoID)) // nil, ok=false when unheld — c.Walk below rejects that case itself.

	if rng == nil {
		spec, size := walkSpecFrom(entry)
		return spec, size, nil, nil
	}
	spec, err := rangedWalkSpecFrom(rng)
	if err != nil {
		return porcelain.WalkSpec{}, 0, nil, err
	}
	var precomputedTotal *int
	if entry != nil {
		precomputedTotal = entry.TakeRangeCount(rng.Base, rng.Branch)
	}
	return spec, pageSizeFrom(entry), precomputedTotal, nil
}

// handleGraphReportFailure records a client-detected graph failure; the message is composed here,
// never taken from the client.
func (r *Router) handleGraphReportFailure(_ context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	var p GraphReportFailureParams
	if err := json.Unmarshal(params, &p); err != nil {
		return nil, ipcerr.Contract("gitrpc: graph.reportFailure: invalid params")
	}
	if err := requireNonEmpty("graph.reportFailure", "repoId", p.RepoID); err != nil {
		return nil, err
	}
	if p.Reason != "corrupted" {
		return nil, ipcerr.Contract("gitrpc: graph.reportFailure: unknown reason")
	}
	c.RecordFailure(gitpath.CleanNFC(p.RepoID), "graph.load", "graph data stream was corrupted; the graph was reset")
	return struct{}{}, nil
}

// handleGraphStream serves graph.stream via Walk.Stream; resumeThroughRow is honoured, as review.ts
// re-opens it after loadMore.
func (r *Router) handleGraphStream(ctx context.Context, c *gitsession.Conn, params json.RawMessage, emit func(payload any, blob []byte) error) error {
	var p GraphStreamParams
	if err := json.Unmarshal(params, &p); err != nil {
		return ipcerr.Contract("gitrpc: graph.stream: invalid params")
	}
	if err := requireNonEmpty("graph.stream", "repoId", p.RepoID); err != nil {
		return err
	}
	p.RepoID = gitpath.CleanNFC(p.RepoID)
	// Fixes graph.stream's chunk echo (RepoID below): it carried the client's raw spelling,
	// repo.changed the NFC one.

	spec, pageSize, precomputedTotal, err := resolveWalkRequest(c, p.RepoID, p.Range)
	if err != nil {
		return err
	}
	status := r.deps.Discovery.Status(ctx, gitPathFrom(r.deps.Registry))
	if status.Kind != "ok" {
		return ipcerr.T(ipcerr.CodeGitUnavailable, "backend.space.gitrpc.gitUnavailable.body", nil)
	}
	w, err := c.Walk(p.RepoID, status.Path, spec, pageSize, precomputedTotal)
	if err != nil {
		recordGraphFailure(ctx, c, p.RepoID, err)
		return mapGitError(err)
	}

	err = w.Stream(ctx, p.ResumeThroughRow, ChunkRows, func(chunk gitsession.StreamChunk) error {
		blob := gitstore.EncodeChunkFrame(chunk.Packed)
		payload := graphChunk{
			RepoID: p.RepoID, Seq: chunk.Seq, From: chunk.From, To: chunk.To,
			Source: chunk.Source, Remaining: chunk.Remaining, Exhausted: chunk.Exhausted,
		}
		return emit(payload, blob)
	})
	if err != nil {
		recordGraphFailure(ctx, c, p.RepoID, err)
		return mapGitError(err)
	}
	return nil
}

func recordGraphFailure(ctx context.Context, c *gitsession.Conn, repoID string, err error) {
	if ctx.Err() == nil {
		c.RecordFailure(repoID, "graph.load", "graph load failed: "+err.Error())
	}
}
