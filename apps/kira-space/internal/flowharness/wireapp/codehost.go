package wireapp

import (
	"context"
	"encoding/json"
	"net/url"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
	"github.com/kirathecat/kira-studio/internal/ipcerr"
)

const codeHostPrefix = "test.codeHost."

// onHost decodes the arguments and runs fn on the code host they name.
func onHost[A any](a *App, args json.RawMessage, id func(A) string, fn func(fakehost.Provider, A) (any, error)) (any, error) {
	return with(args, func(r A) (any, error) {
		host := a.codeHosts[id(r)]
		if host == nil {
			return nil, ipcerr.Internal("no fake code host " + id(r))
		}
		return fn(host, r)
	})
}

// codeHostCall answers one method of a registered fake code host. ctx ends when the backend gives
// the call up, which releases a held one.
func (a *App) codeHostCall(ctx context.Context, method string, args json.RawMessage) (out any, known bool, err error) {
	if !strings.HasPrefix(method, codeHostPrefix) {
		return nil, false, nil
	}
	ref := func(r testseam.CodeHostRef) string { return r.Provider }
	text := func(r testseam.CodeHostTextArgs) string { return r.Provider }
	repo := func(r testseam.CodeHostRepoArgs) string { return r.Provider }
	branch := func(r testseam.CodeHostBranchArgs) string { return r.Provider }
	number := func(r testseam.CodeHostNumberArgs) string { return r.Provider }
	switch method {
	case testseam.CodeHostTerms:
		out, err = onHost(a, args, ref, func(h fakehost.Provider, _ testseam.CodeHostRef) (any, error) {
			return h.Terms(), nil
		})
	case testseam.CodeHostSetup:
		out, err = onHost(a, args, ref, func(h fakehost.Provider, _ testseam.CodeHostRef) (any, error) {
			return h.Setup(), nil
		})
	case testseam.CodeHostCLIStatus:
		out, err = onHost(a, args, func(r testseam.CodeHostCLIStatusArgs) string { return r.Provider },
			func(h fakehost.Provider, r testseam.CodeHostCLIStatusArgs) (any, error) {
				return h.CLIStatus(ctx, r.Refresh), nil
			})
	case testseam.CodeHostParseRemote:
		out, err = onHost(a, args, text, func(h fakehost.Provider, r testseam.CodeHostTextArgs) (any, error) {
			found, ok := h.ParseRemote(r.Text)
			return testseam.CodeHostRemoteResult{Repo: found, OK: ok}, nil
		})
	case testseam.CodeHostClaims:
		out, err = onHost(a, args, text, func(h fakehost.Provider, r testseam.CodeHostTextArgs) (any, error) {
			return testseam.CodeHostBoolResult{OK: h.Claims(ctx, r.Text)}, nil
		})
	case testseam.CodeHostIsChangeRequestURL:
		out, err = onHost(a, args, text, func(h fakehost.Provider, r testseam.CodeHostTextArgs) (any, error) {
			u, err := url.Parse(r.Text)
			return testseam.CodeHostBoolResult{OK: err == nil && h.IsChangeRequestURL(ctx, u)}, nil
		})
	case testseam.CodeHostParseLink:
		out, err = onHost(a, args, text, func(h fakehost.Provider, r testseam.CodeHostTextArgs) (any, error) {
			link, ok := h.ParseLink(r.Text)
			return testseam.CodeHostLinkResult{Link: link, OK: ok}, nil
		})
	case testseam.CodeHostParseChangeRequestLink:
		out, err = onHost(a, args, text, func(h fakehost.Provider, r testseam.CodeHostTextArgs) (any, error) {
			found, n, ok := h.ParseChangeRequestLink(ctx, r.Text)
			return testseam.CodeHostChangeRequestLinkResult{Repo: found, Number: n, OK: ok}, nil
		})
	case testseam.CodeHostStatus:
		out, err = onHost(a, args, repo, func(h fakehost.Provider, r testseam.CodeHostRepoArgs) (any, error) {
			return h.Status(ctx, r.Repo), nil
		})
	case testseam.CodeHostAccount:
		out, err = onHost(a, args, repo, func(h fakehost.Provider, r testseam.CodeHostRepoArgs) (any, error) {
			return testseam.CodeHostAccountResult{Account: h.Account(ctx, r.Repo)}, nil
		})
	case testseam.CodeHostOpen:
		out, err = onHost(a, args, repo, func(h fakehost.Provider, r testseam.CodeHostRepoArgs) (any, error) {
			items, status := h.Open(ctx, r.Repo)
			return testseam.CodeHostListResult{Items: items, Status: status}, nil
		})
	case testseam.CodeHostRepoURL:
		out, err = onHost(a, args, repo, func(h fakehost.Provider, r testseam.CodeHostRepoArgs) (any, error) {
			return testseam.CodeHostURLResult{URL: h.RepoURL(r.Repo)}, nil
		})
	case testseam.CodeHostForCommit:
		out, err = onHost(a, args, func(r testseam.CodeHostCommitArgs) string { return r.Provider },
			func(h fakehost.Provider, r testseam.CodeHostCommitArgs) (any, error) {
				items, status := h.ForCommit(ctx, r.Repo, r.SHA)
				return testseam.CodeHostListResult{Items: items, Status: status}, nil
			})
	case testseam.CodeHostForBranch:
		out, err = onHost(a, args, branch, func(h fakehost.Provider, r testseam.CodeHostBranchArgs) (any, error) {
			items, status := h.ForBranch(ctx, r.Repo, r.Branch)
			return testseam.CodeHostListResult{Items: items, Status: status}, nil
		})
	case testseam.CodeHostBranchURL:
		out, err = onHost(a, args, branch, func(h fakehost.Provider, r testseam.CodeHostBranchArgs) (any, error) {
			return testseam.CodeHostURLResult{URL: h.BranchURL(r.Repo, r.Branch)}, nil
		})
	case testseam.CodeHostChangeRequestURL:
		out, err = onHost(a, args, number, func(h fakehost.Provider, r testseam.CodeHostNumberArgs) (any, error) {
			return testseam.CodeHostURLResult{URL: h.ChangeRequestURL(r.Repo, r.Number)}, nil
		})
	case testseam.CodeHostReviewTarget:
		out, err = onHost(a, args, number, func(h fakehost.Provider, r testseam.CodeHostNumberArgs) (any, error) {
			target, status := h.ReviewTarget(ctx, r.Repo, r.Number)
			return testseam.CodeHostReviewTargetResult{Target: target, Status: status}, nil
		})
	case testseam.CodeHostPage:
		out, err = onHost(a, args, func(r testseam.CodeHostPageArgs) string { return r.Provider },
			func(h fakehost.Provider, r testseam.CodeHostPageArgs) (any, error) {
				page, status := h.Page(ctx, r.Repo, r.Cursor, r.First)
				return testseam.CodeHostPageResult{Page: page, Status: status}, nil
			})
	case testseam.CodeHostProbe:
		out, err = onHost(a, args, func(r testseam.CodeHostProbeArgs) string { return r.Provider },
			func(h fakehost.Provider, r testseam.CodeHostProbeArgs) (any, error) {
				changed, etag, status := h.Probe(ctx, r.Repo, r.ETag)
				return testseam.CodeHostProbeResult{Changed: changed, ETag: etag, Status: status}, nil
			})
	case testseam.CodeHostChecks:
		out, err = onHost(a, args, func(r testseam.CodeHostChecksArgs) string { return r.Provider },
			func(h fakehost.Provider, r testseam.CodeHostChecksArgs) (any, error) {
				items, status := h.Checks(ctx, r.Repo, r.NodeIDs)
				return testseam.CodeHostListResult{Items: items, Status: status}, nil
			})
	case testseam.CodeHostSubmitReview:
		out, err = onHost(a, args, func(r testseam.CodeHostReviewArgs) string { return r.Provider },
			func(h fakehost.Provider, r testseam.CodeHostReviewArgs) (any, error) {
				return h.SubmitReview(ctx, r.Repo, r.Number, r.Review), nil
			})
	case testseam.CodeHostComment:
		out, err = onHost(a, args, func(r testseam.CodeHostCommentArgs) string { return r.Provider },
			func(h fakehost.Provider, r testseam.CodeHostCommentArgs) (any, error) {
				return h.Comment(ctx, r.Repo, r.Number, r.Body), nil
			})
	case testseam.CodeHostCommentOnLines:
		out, err = onHost(a, args, func(r testseam.CodeHostLineCommentArgs) string { return r.Provider },
			func(h fakehost.Provider, r testseam.CodeHostLineCommentArgs) (any, error) {
				return h.CommentOnLines(ctx, r.Repo, r.Number, r.Comment), nil
			})
	default:
		return nil, false, nil
	}
	return out, true, err
}
