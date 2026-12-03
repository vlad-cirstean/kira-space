package gitrpc

import (
	"context"
	"encoding/json"
	"errors"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitaskpass"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/catfile"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitpath"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/oplog"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
	"github.com/kirathecat/kira-studio/internal/notify"
)

// Deps is everything a Router needs; nothing more reaches it.
type Deps struct {
	Discovery     *gitclient.Discovery
	Runner        gitclient.Runner
	Registry      *gitsession.Registry
	ServerVersion string
	// Askpass is the credential broker; nil when it failed to start (every remote op then runs without askpass interposition, never a fatal boot error).
	Askpass *gitaskpass.Broker
	// DateFormat reads Kira Space's appearance.dateFormat; nil means "relative".
	DateFormat func() string
}

// Handlers is gitrpc's two-function method table; gitrpc must not import internal/bridge, which adapts these onto GitService and the graph data plane.
type Handlers struct {
	Request func(ctx context.Context, method string, params json.RawMessage) (any, error)
	// GraphStream serves graph.stream for the graph data plane, calling emit per chunk.
	GraphStream func(ctx context.Context, params json.RawMessage, emit func(payload any, blob []byte) error) error
}

// repoSettingsQueueCap bounds each connection's repoSettings.changed mailbox; a full queue drops its oldest entry, since every payload is a full snapshot.
const repoSettingsQueueCap = 8

// Router builds a per-connection Handlers over one shared Deps, so repository-touching methods route through that connection's
// gitsession.Conn (its holds, its Emit) rather than a global registry.
type Router struct {
	deps Deps

	// repoSettingsChanged fans out repoSettings.set's result to every connected client, not only the one that changed it (the cross-connection
	// regression guard); one Router-wide notify.Emitter, as dbmcp and gitcred use.
	repoSettingsChanged notify.Emitter[RepoSettingsChangedPayload]
}

// New constructs a Router over deps.
func New(deps Deps) *Router { return &Router{deps: deps} }

// ForConn returns the Handlers internal/bridge serves for one connection: c is closed over by repo.open/repo.close (close releases this connection's hold, never evicts globally).
// It subscribes c to repoSettingsChanged until c.Done; c.Emit is mutex-guarded because c.SetEmit runs just after ForConn returns, so a racing event no-ops.
// Each connection gets a bounded mailbox (repoSettingsQueueCap) and one forwarding goroutine (several could reorder), so a wedged connection stalls only itself; dropping the oldest is safe.
func (r *Router) ForConn(c *gitsession.Conn) Handlers {
	settingsQueue := make(chan RepoSettingsChangedPayload, repoSettingsQueueCap)
	unsubscribeRepoSettings := r.repoSettingsChanged.Subscribe(func(payload RepoSettingsChangedPayload) {
		select {
		case settingsQueue <- payload:
		default:
			// The queue is full (the connection is badly behind): drop the oldest snapshot and enqueue the newest; both selects have a default so a race with the draining goroutine never blocks.
			select {
			case <-settingsQueue:
			default:
			}
			select {
			case settingsQueue <- payload:
			default:
			}
		}
	})
	go func() {
		for {
			select {
			case payload := <-settingsQueue:
				c.Emit("repoSettings.changed", payload)
			case <-c.Done():
				return
			}
		}
	}()
	go func() {
		<-c.Done()
		unsubscribeRepoSettings()
	}()

	return Handlers{
		Request: func(ctx context.Context, method string, params json.RawMessage) (any, error) {
			h, ok := requestHandlers[method]
			if !ok {
				return nil, ipcerr.T(ipcerr.CodeUnknownMethod, "backend.space.gitrpc.unknownMethod.body", map[string]string{"method": method})
			}
			return h(r, oplog.WithOrigin(ctx, c.Origin()), c, params)
		},
		GraphStream: func(ctx context.Context, params json.RawMessage, emit func(payload any, blob []byte) error) error {
			return r.handleGraphStream(oplog.WithOrigin(ctx, c.Origin()), c, params, emit)
		},
	}
}

// requestHandler is one requestHandlers entry's uniform signature; each entry adapts its handler (handleAppInit takes no c/params, handleRepoClose is a package func).
type requestHandler func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error)

// requestHandlers is ForConn's dispatch table: one entry per RPC method Request accepts.
var requestHandlers = map[string]requestHandler{
	"app.init": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleAppInit(ctx), nil
	},
	"repo.open": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleRepoOpen(ctx, c, params)
	},
	"repo.close": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return handleRepoClose(c, params)
	},
	"graph.status": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleGraphStatus(ctx, c, params)
	},
	"graph.loadMore": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleGraphLoadMore(ctx, c, params)
	},
	"graph.refresh": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleGraphRefresh(ctx, c, params)
	},
	"graph.reportFailure": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleGraphReportFailure(ctx, c, params)
	},
	"commit.detail": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleCommitDetail(ctx, c, params)
	},
	"commit.fileDiff": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleCommitFileDiff(ctx, c, params)
	},
	"file.read": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleFileRead(ctx, c, params)
	},
	"file.goToTarget": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleFileGoToTarget(ctx, c, params)
	},
	"blame.line": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleBlameLine(ctx, c, params)
	},
	"working.detail": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleWorkingDetail(ctx, c, params)
	},
	"refs.list": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleRefsList(ctx, c, params)
	},
	"status.get": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleStatusGet(ctx, c, params)
	},
	"preflight.checkout": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handlePreflightCheckout(ctx, c, params)
	},
	"stash.list": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleStashList(ctx, c, params)
	},
	"stash.show": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleStashShow(ctx, c, params)
	},
	"preflight.stashBranch": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handlePreflightStashBranch(ctx, c, params)
	},
	"op.run": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleOpRun(ctx, c, params)
	},
	"review.resolveBase": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleReviewResolveBase(ctx, c, params)
	},
	"remote.pullPreflight": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleRemotePullPreflight(ctx, c, params)
	},
	"remote.pushPreflight": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleRemotePushPreflight(ctx, c, params)
	},
	"remote.run": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleRemoteRun(ctx, c, params)
	},
	"remote.cancel": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleRemoteCancel(ctx, c, params)
	},
	"review.files": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleReviewFiles(ctx, c, params)
	},
	"review.removed.list": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleReviewRemovedList(ctx, c, params)
	},
	"review.removed.dismiss": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleReviewRemovedDismiss(ctx, c, params)
	},
	"review.fileDiff": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleReviewFileDiff(ctx, c, params)
	},
	"review.snapshot": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleReviewSnapshot(ctx, c, params)
	},
	"review.mark": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleReviewMark(ctx, c, params)
	},
	"review.markMany": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleReviewMarkMany(ctx, c, params)
	},
	"review.comment.add": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleReviewCommentAdd(ctx, c, params)
	},
	"review.comment.list": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleReviewCommentList(ctx, c, params)
	},
	"review.comment.remove": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleReviewCommentRemove(ctx, c, params)
	},
	"review.comment.setState": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleReviewCommentSetState(ctx, c, params)
	},
	"review.comment.edit": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleReviewCommentEdit(ctx, c, params)
	},
	"review.comment.clear": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleReviewCommentClear(ctx, c, params)
	},
	"review.comment.export": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleReviewCommentExport(ctx, c, params)
	},
	"repoSettings.get": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleRepoSettingsGet(ctx, c, params)
	},
	"repoSettings.set": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleRepoSettingsSet(ctx, c, params)
	},
	"search.run": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleSearchRun(ctx, c, params)
	},
	"commit.resolveChangeRequests": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleCommitResolveChangeRequests(ctx, c, params)
	},
	"branch.resolveChangeRequest": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleBranchResolveChangeRequest(ctx, c, params)
	},
	"branch.changeRequestIndex": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleBranchChangeRequestIndex(ctx, c, params)
	},
	"branch.syncChangeRequests": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleBranchSyncChangeRequests(ctx, c, params)
	},
	"gitHost.info": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleGitHostInfo(ctx, c, params)
	},
	"gitHost.providers": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleGitHostProviders(ctx, c, params)
	},
	"changeRequest.browserUrl": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleChangeRequestBrowserUrl(ctx, c, params)
	},
	"changeRequest.reviewState": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleChangeRequestReviewState(ctx, c, params)
	},
	"changeRequest.submitReview": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleChangeRequestSubmitReview(ctx, c, params)
	},
	"changeRequest.lineComment": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleChangeRequestLineComment(ctx, c, params)
	},
	"changeRequest.comment": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleChangeRequestComment(ctx, c, params)
	},
	"worktree.list": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handleWorktreeList(ctx, c, params)
	},
	"preflight.worktreeAdd": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handlePreflightWorktreeAdd(ctx, c, params)
	},
	"preflight.worktreeRemove": func(r *Router, ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
		return r.handlePreflightWorktreeRemove(ctx, c, params)
	},
}

func (r *Router) handleAppInit(ctx context.Context) AppInitResult {
	return AppInitResult{
		ServerVersion: r.deps.ServerVersion,
		Git:           r.deps.Discovery.Status(ctx, gitPathFrom(r.deps.Registry)),
		DateFormat:    r.dateFormat(),
	}
}

func (r *Router) dateFormat() string {
	if r.deps.DateFormat == nil {
		return "relative"
	}
	return r.deps.DateFormat()
}

// gitPathFrom names Registry.Settings' three-value destructure so Discovery.Status call sites do not repeat it; only the third value (git path) is used.
func gitPathFrom(reg *gitsession.Registry) string {
	_, _, gitPath := reg.Settings()
	return gitPath
}

func (r *Router) handleRepoOpen(ctx context.Context, c *gitsession.Conn, params json.RawMessage) (any, error) {
	var p RepoOpenParams
	if err := json.Unmarshal(params, &p); err != nil {
		return nil, ipcerr.Contract("gitrpc: repo.open: invalid params")
	}
	if p.Path == "" {
		return nil, ipcerr.Contract("gitrpc: repo.open: path is required")
	}
	p.Path = gitpath.CleanNFC(p.Path) // a client-supplied directory param (tier 1)

	status := r.deps.Discovery.Status(ctx, gitPathFrom(r.deps.Registry))
	if status.Kind != "ok" {
		return RepoOpenResult{Kind: "gitUnavailable", Git: &status}, nil
	}

	summary, err := c.Open(ctx, r.deps.Registry, status.Path, p.Path)
	if err != nil {
		if kind, ok := gitclient.KindOf(err); ok && kind == gitclient.KindNotARepository {
			return RepoOpenResult{Kind: "notARepository", Path: p.Path}, nil
		}
		return nil, mapGitError(err)
	}
	// Compose the summary with the entry's LIVE head, not the value Identify froze at the first window's open: a later window must see HEAD as it stands now.
	if entry, ok := c.Entry(summary.RepoID); ok {
		if head, herr := entry.Head(ctx); herr == nil {
			summary.Head = head
		}
	}
	return RepoOpenResult{Kind: "ok", Repo: &summary}, nil
}

func handleRepoClose(c *gitsession.Conn, params json.RawMessage) (any, error) {
	var p RepoCloseParams
	if err := json.Unmarshal(params, &p); err != nil {
		return nil, ipcerr.Contract("gitrpc: repo.close: invalid params")
	}
	if p.RepoID == "" {
		return nil, ipcerr.Contract("gitrpc: repo.close: repoId is required")
	}
	// CloseRepo's map is keyed by the NFC RepoID (Identify normalizes); a decomposed repoId for a non-ASCII path used to no-op silently,
	// leaking the connection's RepoEntry refcount and watcher subscription.
	c.CloseRepo(gitpath.CleanNFC(p.RepoID)) // idempotent: repo.close always answers {}
	return struct{}{}, nil
}

// mapGitError turns gitclient's closed error vocabulary into ipcerr codes so classification survives the wire: the bridge folds any
// non-*ipcerr.Error into E_INTERNAL, but a git failure must cross as E_GIT_<KIND>.
func mapGitError(err error) error {
	switch {
	case errors.Is(err, gitsession.ErrRepoNotHeld), errors.Is(err, gitsession.ErrRepoTornDown):
		// Ordinary under concurrency: a request racing repo.close, teardown or a replaced walk. The client must tell this from a server fault.
		return ipcerr.T(ipcerr.CodeConflict, "backend.space.gitrpc.repoNotOpen.body", nil)
	case errors.Is(err, catfile.ErrInvalidRev):
		return ipcerr.BadRequest(err.Error())
	case errors.Is(err, gitreview.ErrStoreClosed):
		return ipcerr.T(ipcerr.CodeGitUnavailable, "backend.space.gitrpc.reviewStoreClosed.body", nil)
	}
	kind, ok := gitclient.KindOf(err)
	if !ok {
		return err
	}
	return ipcerr.New(string(gitErrorCode(kind)), err.Error())
}

// gitErrorCode maps gitclient's closed ErrorKind vocabulary to its E_GIT_* wire code.
func gitErrorCode(kind gitclient.ErrorKind) ipcerr.Code {
	switch kind {
	case gitclient.KindNotARepository:
		return ipcerr.CodeGitNotARepository
	case gitclient.KindPermissionDenied:
		return ipcerr.CodeGitPermissionDenied
	case gitclient.KindCancelled:
		return ipcerr.CodeGitCancelled
	case gitclient.KindTimeout:
		return ipcerr.CodeGitTimeout
	default:
		return ipcerr.CodeGitUnknown
	}
}
