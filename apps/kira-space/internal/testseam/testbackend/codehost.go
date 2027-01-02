//go:build kiratest

package testbackend

import (
	"context"
	"encoding/json"
	"net/url"
	"sync"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/clisetup"
	wgithost "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostadapter"
)

// codeHost is a code host of the test's: every method is a host call. A held answer holds the
// caller until its ctx ends; a late one is dropped.
type codeHost struct {
	host hostadapter.Caller
	id   string
	// texts keeps the answers that depend on their text alone, so a busy repo does not ask twice.
	texts sync.Map
}

func newCodeHost(host hostadapter.Caller, id string) *codeHost {
	return &codeHost{host: host, id: id}
}

type textKey struct {
	method string
	args   any
}

// kept is ask for an answer that never changes for args; a failed call is not kept.
func kept[R any](p *codeHost, method string, args any) R {
	key := textKey{method, args}
	if v, ok := p.texts.Load(key); ok {
		return v.(R)
	}
	out, err := ask[R](context.Background(), p.host, method, args)
	if err != nil {
		quiet(method, err)
		return out
	}
	p.texts.Store(key, out)
	return out
}

// convert copies v into the type of the same JSON on the other side of the host link.
func convert[T, F any](v F) T {
	var out T
	raw, err := json.Marshal(v)
	if err == nil {
		err = json.Unmarshal(raw, &out)
	}
	quiet("convert", err)
	return out
}

func wireRepo(r githost.Repo) wgithost.Repo { return convert[wgithost.Repo](r) }

func failed(err error) githost.Status {
	return githost.Status{Kind: githost.KindNotFound, Reason: err.Error()}
}

func status(s testseam.HostStatus) githost.Status {
	out := githost.Status{
		Kind: s.Kind, Path: s.Path, Version: s.Version, Host: s.Host, Account: s.Account, Site: s.Site,
		Probed: s.Probed, Reason: s.Reason, RateLimited: s.RateLimited, Gone: s.Gone,
	}
	if s.ResetAtMs != 0 {
		out.ResetAt = time.UnixMilli(s.ResetAtMs)
	}
	return out
}

func (p *codeHost) askStatus(ctx context.Context, method string, args any) githost.Status {
	out, err := ask[testseam.HostStatus](ctx, p.host, method, args)
	if err != nil {
		return failed(err)
	}
	return status(out)
}

func (p *codeHost) askList(ctx context.Context, method string, args any) ([]githost.ChangeRequest, githost.Status) {
	out, err := ask[testseam.CodeHostListResult](ctx, p.host, method, args)
	if err != nil {
		return nil, failed(err)
	}
	return convert[[]githost.ChangeRequest](out.Items), status(out.Status)
}

func (p *codeHost) text(s string) testseam.CodeHostTextArgs {
	return testseam.CodeHostTextArgs{Provider: p.id, Text: s}
}

func (p *codeHost) repo(r githost.Repo) testseam.CodeHostRepoArgs {
	return testseam.CodeHostRepoArgs{Provider: p.id, Repo: wireRepo(r)}
}

func (p *codeHost) number(r githost.Repo, n int) testseam.CodeHostNumberArgs {
	return testseam.CodeHostNumberArgs{Provider: p.id, Repo: wireRepo(r), Number: n}
}

func (p *codeHost) ID() string { return p.id }

func (p *codeHost) Terms() githost.Terms {
	return convert[githost.Terms](kept[wgithost.Terms](p, testseam.CodeHostTerms, testseam.CodeHostRef{Provider: p.id}))
}

func (p *codeHost) ParseRemote(remoteURL string) (githost.Repo, bool) {
	out := kept[testseam.CodeHostRemoteResult](p, testseam.CodeHostParseRemote, p.text(remoteURL))
	return convert[githost.Repo](out.Repo), out.OK
}

func (p *codeHost) Claims(ctx context.Context, host string) bool {
	out, err := ask[testseam.CodeHostBoolResult](ctx, p.host, testseam.CodeHostClaims, p.text(host))
	quiet(testseam.CodeHostClaims, err)
	return out.OK
}

func (p *codeHost) Status(ctx context.Context, r githost.Repo) githost.Status {
	return p.askStatus(ctx, testseam.CodeHostStatus, p.repo(r))
}

func (p *codeHost) Account(ctx context.Context, r githost.Repo) string {
	out, err := ask[testseam.CodeHostAccountResult](ctx, p.host, testseam.CodeHostAccount, p.repo(r))
	quiet(testseam.CodeHostAccount, err)
	return out.Account
}

func (p *codeHost) ForCommit(ctx context.Context, r githost.Repo, sha string) ([]githost.ChangeRequest, githost.Status) {
	return p.askList(ctx, testseam.CodeHostForCommit, testseam.CodeHostCommitArgs{Provider: p.id, Repo: wireRepo(r), SHA: sha})
}

func (p *codeHost) ForBranch(ctx context.Context, r githost.Repo, branch string) ([]githost.ChangeRequest, githost.Status) {
	return p.askList(ctx, testseam.CodeHostForBranch, testseam.CodeHostBranchArgs{Provider: p.id, Repo: wireRepo(r), Branch: branch})
}

func (p *codeHost) Open(ctx context.Context, r githost.Repo) ([]githost.ChangeRequest, githost.Status) {
	return p.askList(ctx, testseam.CodeHostOpen, p.repo(r))
}

func (p *codeHost) url(method string, args any) string {
	return kept[testseam.CodeHostURLResult](p, method, args).URL
}

func (p *codeHost) ChangeRequestURL(r githost.Repo, number int) string {
	return p.url(testseam.CodeHostChangeRequestURL, p.number(r, number))
}

func (p *codeHost) RepoURL(r githost.Repo) string {
	return p.url(testseam.CodeHostRepoURL, p.repo(r))
}

func (p *codeHost) BranchURL(r githost.Repo, branch string) string {
	return p.url(testseam.CodeHostBranchURL, testseam.CodeHostBranchArgs{Provider: p.id, Repo: wireRepo(r), Branch: branch})
}

func (p *codeHost) IsChangeRequestURL(ctx context.Context, u *url.URL) bool {
	out, err := ask[testseam.CodeHostBoolResult](ctx, p.host, testseam.CodeHostIsChangeRequestURL, p.text(u.String()))
	quiet(testseam.CodeHostIsChangeRequestURL, err)
	return out.OK
}

func (p *codeHost) ParseLink(raw string) (githost.Link, bool) {
	out := kept[testseam.CodeHostLinkResult](p, testseam.CodeHostParseLink, p.text(raw))
	return convert[githost.Link](out.Link), out.OK
}

func (p *codeHost) Page(ctx context.Context, r githost.Repo, cursor string, first int) (githost.ChangeRequestPage, githost.Status) {
	out, err := ask[testseam.CodeHostPageResult](ctx, p.host, testseam.CodeHostPage,
		testseam.CodeHostPageArgs{Provider: p.id, Repo: wireRepo(r), Cursor: cursor, First: first})
	if err != nil {
		return githost.ChangeRequestPage{}, failed(err)
	}
	return convert[githost.ChangeRequestPage](out.Page), status(out.Status)
}

func (p *codeHost) Probe(ctx context.Context, r githost.Repo, etag string) (bool, string, githost.Status) {
	out, err := ask[testseam.CodeHostProbeResult](ctx, p.host, testseam.CodeHostProbe,
		testseam.CodeHostProbeArgs{Provider: p.id, Repo: wireRepo(r), ETag: etag})
	if err != nil {
		return false, "", failed(err)
	}
	return out.Changed, out.ETag, status(out.Status)
}

func (p *codeHost) Checks(ctx context.Context, r githost.Repo, nodeIDs []string) ([]githost.ChangeRequest, githost.Status) {
	return p.askList(ctx, testseam.CodeHostChecks, testseam.CodeHostChecksArgs{Provider: p.id, Repo: wireRepo(r), NodeIDs: nodeIDs})
}

func (p *codeHost) ReviewTarget(ctx context.Context, r githost.Repo, number int) (githost.ReviewTarget, githost.Status) {
	out, err := ask[testseam.CodeHostReviewTargetResult](ctx, p.host, testseam.CodeHostReviewTarget, p.number(r, number))
	if err != nil {
		return githost.ReviewTarget{}, failed(err)
	}
	return convert[githost.ReviewTarget](out.Target), status(out.Status)
}

func (p *codeHost) SubmitReview(ctx context.Context, r githost.Repo, number int, rv githost.Review) githost.Status {
	return p.askStatus(ctx, testseam.CodeHostSubmitReview, testseam.CodeHostReviewArgs{Provider: p.id, Repo: wireRepo(r), Number: number, Review: convert[wgithost.Review](rv)})
}

func (p *codeHost) Comment(ctx context.Context, r githost.Repo, number int, body string) githost.Status {
	return p.askStatus(ctx, testseam.CodeHostComment, testseam.CodeHostCommentArgs{Provider: p.id, Repo: wireRepo(r), Number: number, Body: body})
}

func (p *codeHost) ParseChangeRequestLink(ctx context.Context, raw string) (githost.Repo, int, bool) {
	out, err := ask[testseam.CodeHostChangeRequestLinkResult](ctx, p.host, testseam.CodeHostParseChangeRequestLink, p.text(raw))
	quiet(testseam.CodeHostParseChangeRequestLink, err)
	return convert[githost.Repo](out.Repo), out.Number, out.OK
}

func (p *codeHost) CommentOnLines(ctx context.Context, r githost.Repo, number int, c githost.LineComment) githost.Status {
	return p.askStatus(ctx, testseam.CodeHostCommentOnLines, testseam.CodeHostLineCommentArgs{Provider: p.id, Repo: wireRepo(r), Number: number, Comment: convert[wgithost.LineComment](c)})
}

func (p *codeHost) Setup() clisetup.Setup {
	return kept[clisetup.Setup](p, testseam.CodeHostSetup, testseam.CodeHostRef{Provider: p.id})
}

func (p *codeHost) CLIStatus(ctx context.Context, refresh bool) githost.Status {
	return p.askStatus(ctx, testseam.CodeHostCLIStatus, testseam.CodeHostCLIStatusArgs{Provider: p.id, Refresh: refresh})
}

var (
	_ githost.Provider                  = (*codeHost)(nil)
	_ githost.ChangeRequestSync         = (*codeHost)(nil)
	_ githost.ChangeRequestReviews      = (*codeHost)(nil)
	_ githost.ChangeRequestLinks        = (*codeHost)(nil)
	_ githost.ChangeRequestLineComments = (*codeHost)(nil)
	_ githost.CLISetup                  = (*codeHost)(nil)
)
