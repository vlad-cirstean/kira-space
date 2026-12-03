package gitrpc

import (
	"context"
	"encoding/json"
	"errors"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpath"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsearch"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

// DefaultSearchLimit mirrors upstream's own DEFAULT_SEARCH_LIMIT (gitsearch.DefaultLimit, D11),
// restated under the wire layer's own name — the same "own name, one alias" precedent graph.go's
// ChunkRows sets for CHUNK_ROWS.
const DefaultSearchLimit = gitsearch.DefaultLimit

// MaxSearchLimit bounds a client-supplied limit: hits are built in memory before the frame cap
// can refuse them.
const MaxSearchLimit = DefaultSearchLimit * 10

// handleSearchRun serves search.run: the git-backed tail scan. search.run carries no
// `range`/`scope` of its own (contract.ts's own doc comment: "the tail scan is commits-only");
// this resolves and, if needed, lazily opens the connection's current GRAPH walk exactly as
// graph.loadMore/graph.stream already do when no walk has been opened yet, so a client
// that calls search.run before ever touching the graph still gets a real answer over the same rev
// set the graph would show.
// handleSearchRun stays on its own hand-rolled dispatch, same reason as graph.go's
// own four handlers just above it in the doc: it resolves through c.Walk, not entryFor, and lazily
// opens the walk rather than erroring on an unheld repo. Only the plain "repoId is required" check
// is shared, via requireNonEmpty.
func (r *Router) handleSearchRun(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	var p SearchRunParams
	if err := json.Unmarshal(params, &p); err != nil {
		return nil, ipcerr.Contract("gitrpc: search.run: invalid params")
	}
	if err := requireNonEmpty("search.run", "repoId", p.RepoID); err != nil {
		return nil, err
	}
	p.RepoID = gitpath.CleanNFC(p.RepoID) // G31 round-2 architecture/security review, finding #4.

	// D7's own empty-query short-circuit, taken here too: no reason to open a walk (a side
	// effect for a client that has never touched the graph) or spawn a process for a query with
	// nothing in it.
	if p.Query.Text == "" {
		return SearchRunResult{Kind: "ok", Hits: []SearchHit{}, Complete: true}, nil
	}

	limit := DefaultSearchLimit
	if p.Limit != nil && *p.Limit > 0 {
		limit = min(*p.Limit, MaxSearchLimit)
	}

	status := r.deps.Discovery.Status(ctx, gitPathFrom(r.deps.Registry))
	if status.Kind != "ok" {
		return nil, ipcerr.T(ipcerr.CodeGitUnavailable, "backend.space.gitrpc.gitUnavailable.body", nil)
	}
	spec, pageSize, precomputedTotal, err := resolveWalkRequest(c, p.RepoID, nil)
	if err != nil {
		return nil, err
	}
	w, err := c.Walk(p.RepoID, status.Path, spec, pageSize, precomputedTotal)
	if err != nil {
		return nil, mapGitError(err)
	}

	q := gitsearch.Query{
		Text:          p.Query.Text,
		CaseSensitive: p.Query.CaseSensitive,
		WholeWord:     p.Query.WholeWord,
		Regex:         p.Query.Regex,
	}
	result, err := w.Search(ctx, q, limit)
	if err != nil {
		switch {
		case errors.Is(err, gitsearch.ErrInvalidPattern):
			return SearchRunResult{Kind: "invalidPattern", Message: err.Error()}, nil
		default:
			return nil, mapGitError(err)
		}
	}

	hits := make([]SearchHit, 0, len(result.Hits))
	for _, h := range result.Hits {
		fields := make([]string, 0, len(h.Fields))
		for _, f := range h.Fields {
			fields = append(fields, string(f))
		}
		hits = append(hits, SearchHit{
			SHA: h.SHA, Subject: h.Subject, AuthorName: h.AuthorName, AuthorEmail: h.AuthorEmail,
			AuthorTime: h.AuthorTime, Fields: fields,
		})
	}
	return SearchRunResult{
		Kind: "ok", Hits: hits, Total: result.Total, Truncated: result.Truncated,
		Scanned: result.Scanned, Complete: result.Complete,
	}, nil
}
