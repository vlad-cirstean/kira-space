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

// ChunkRows is how many rows one graph.stream wire chunk carries.
const ChunkRows = 500

// walkSpecFrom resolves entry's stored kiraSpace.graph.* settings (falling back to the schema's "all"/5000 defaults when entry is nil or
// nothing is stored) into a WalkSpec and a concrete page size.
func walkSpecFrom(entry *gitsession.RepoEntry) (porcelain.WalkSpec, int) {
	return porcelain.WalkSpec{Scope: repoGraphScope(entry), ExcludeStash: excludeStashFor(entry)}, pageSizeFrom(entry)
}

// excludeStashFor is the settings-side wiring for the "off" half of kiraSpace.stash.showInGraph, read server-side from the repo's stored
// settings (no wire change). A nil entry (no repo.open yet) reads false, the setting's default.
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

// repoGraphScope is walkSpecFrom's scope default: "all" when entry is nil (no repo.open yet; c.Walk requires a held repo) or the repo never stored a scope.
func repoGraphScope(entry *gitsession.RepoEntry) string {
	if entry != nil {
		if stored := entry.RepoSettings().GraphScope; stored != "" {
			return stored
		}
	}
	return "all"
}

// rangedWalkSpecFrom validates rng's base/branch (`merge-base` takes revisions as separate argv tokens, so a leading "-" is refused) and returns the ranged WalkSpec.
// Scope stays empty and IncludeStash false: RevSetArgs ignores Scope for a ranged walk but matchesSpec compares it, and a stash is not a branch's commit.
func rangedWalkSpecFrom(rng *CommitRangeParams) (porcelain.WalkSpec, error) {
	if err := validRefArg("range.base", rng.Base); err != nil {
		return porcelain.WalkSpec{}, err
	}
	if err := validRefArg("range.branch", rng.Branch); err != nil {
		return porcelain.WalkSpec{}, err
	}
	return porcelain.WalkSpec{Range: &porcelain.RangeSpec{Base: rng.Base, Branch: rng.Branch}}, nil
}

// graph.status/loadMore/refresh/stream keep hand-rolled dispatch: they resolve through c.Walk/WalkFor/ReviewWalkFor and tolerate an unheld repo
// (an unopened walk answers a zero-value result), which handleRepoCall's entryFor gate would turn into an error. Only requireNonEmpty is shared.
func (r *Router) handleGraphStatus(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	var p GraphStatusParams
	if err := json.Unmarshal(params, &p); err != nil {
		return nil, ipcerr.Contract("gitrpc: graph.status: invalid params")
	}
	if err := requireNonEmpty("graph.status", "repoId", p.RepoID); err != nil {
		return nil, err
	}
	// Conn's maps are keyed by the NFC RepoID (Identify normalizes), so a decomposed repoId for a non-ASCII path would fail ErrRepoNotHeld here
	// even though commit.detail/file.read (entryFor) normalize.
	p.RepoID = gitpath.CleanNFC(p.RepoID)

	// `range` present: the review walk's counters, never the graph's.
	if p.Range != nil {
		if _, err := rangedWalkSpecFrom(p.Range); err != nil {
			return nil, err
		}
		w, ok := c.ReviewWalkFor(p.RepoID)
		if !ok {
			// The same zero-value answer as for an unopened graph walk.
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
		// An unopened walk answers a zero-value result.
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

	// `range` present: pages the review walk, never the graph's.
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

	// graph.refresh has no `range` — the review view has no refresh affordance.
	w, ok := c.WalkFor(p.RepoID)
	if !ok {
		return GraphRefreshResult{Restarted: false}, nil
	}
	w.MarkRefresh()
	return GraphRefreshResult{Restarted: true}, nil
}

// resolveWalkRequest is the range-vs-scope resolution shared by graph.loadMore/graph.stream: a `range` validates the refs and peeks the per-repo
// range-count slot (a miss passes nil and logsession counts itself); otherwise it resolves the stored scope/pageSize.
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

// handleGraphReportFailure records a client-detected graph failure. The message is composed here,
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

// handleGraphStream serves graph.stream via gitsession.Walk.Stream: each StreamChunk is packed to a FlatBuffer (gitstore.EncodeChunkFrame) and emitted as the envelope's blob.
// Conn.Walk reuses one *Walk and cache per range spec. review.ts re-opens graph.stream after graph.loadMore; restarting at row 0 would re-send every cached row
// (quadratic in pages), so resumeThroughRow is honoured as on the non-ranged path (Walk.Stream clamps it).
func (r *Router) handleGraphStream(ctx context.Context, c *gitsession.Conn, params json.RawMessage, emit func(payload any, blob []byte) error) error {
	var p GraphStreamParams
	if err := json.Unmarshal(params, &p); err != nil {
		return ipcerr.Contract("gitrpc: graph.stream: invalid params")
	}
	if err := requireNonEmpty("graph.stream", "repoId", p.RepoID); err != nil {
		return err
	}
	p.RepoID = gitpath.CleanNFC(p.RepoID)
	// Also fixes graph.stream's chunk echo (RepoID: p.RepoID below): it carried the client's raw spelling while repo.changed events carried the NFC one.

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

// recordGraphFailure logs a server-side graph load failure; cancellation and teardown log nothing.
func recordGraphFailure(ctx context.Context, c *gitsession.Conn, repoID string, err error) {
	if ctx.Err() == nil {
		c.RecordFailure(repoID, "graph.load", "graph load failed: "+err.Error())
	}
}
