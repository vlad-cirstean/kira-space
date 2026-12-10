package github

import (
	"context"
	"fmt"
	"net/url"
	"regexp"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/cliprobe"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/clisetup"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
)

// ProviderID is this provider's setting value and registry key.
const ProviderID = "github"

// primaryHost is gh's default sign-in host.
const primaryHost = "github.com"

// Options are the `gh` seams; nil takes the real one.
type Options struct {
	Locator cliprobe.Locator
	Runner  Runner
	Clock   cliprobe.Clock
}

// Provider adapts Client to the githost roles.
type Provider struct{ client *Client }

var (
	_ githost.Provider          = (*Provider)(nil)
	_ githost.ChangeRequestSync = (*Provider)(nil)

	_ githost.ChangeRequestReviews      = (*Provider)(nil)
	_ githost.ChangeRequestLineComments = (*Provider)(nil)
	_ githost.BranchLinks               = (*Provider)(nil)
	_ githost.CLISetup                  = (*Provider)(nil)
)

// New builds the GitHub provider over `gh`.
func New(o Options) *Provider {
	if o.Locator == nil {
		o.Locator = cliprobe.NewPathLocator("gh", cliprobe.HomebrewPaths("gh")...)
	}
	if o.Runner == nil {
		o.Runner = NewExecRunner()
	}
	if o.Clock == nil {
		o.Clock = cliprobe.NewRealClock()
	}
	return &Provider{client: NewClient(NewDiscovery(o.Locator, o.Runner, o.Clock), o.Runner)}
}

func (p *Provider) ID() string { return ProviderID }

func (p *Provider) Terms() githost.Terms {
	return githost.Terms{
		Label: "GitHub", ChangeRequest: "Pull request", ChangeRequestNoun: "pull request",
		ChangeRequestShort: "PR", CLI: "GitHub CLI (gh)",
	}
}

func (p *Provider) ParseRemote(remoteURL string) (githost.Repo, bool) {
	r, ok := ParseRemote(remoteURL)
	return githost.Repo(r), ok
}

// Claims is github.com or a host `gh` authenticated against.
func (p *Provider) Claims(ctx context.Context, host string) bool {
	if strings.EqualFold(host, primaryHost) {
		return true
	}
	for _, h := range p.client.Hosts(ctx) {
		if strings.EqualFold(h, host) {
			return true
		}
	}
	return false
}

func (p *Provider) Status(ctx context.Context, r githost.Repo) githost.Status {
	return toStatus(p.client.discovery.Status(ctx, r.Host))
}

func (p *Provider) Account(ctx context.Context, r githost.Repo) string {
	return p.client.Account(ctx, r.Host)
}

func (p *Provider) ForCommit(ctx context.Context, r githost.Repo, sha string) ([]githost.ChangeRequest, githost.Status) {
	prs, s := p.client.PullsForCommit(ctx, Repo(r), sha)
	return toChangeRequests(prs), toStatus(s)
}

func (p *Provider) ForBranch(ctx context.Context, r githost.Repo, branch string) ([]githost.ChangeRequest, githost.Status) {
	prs, s := p.client.PullsForBranch(ctx, Repo(r), branch)
	return toChangeRequests(prs), toStatus(s)
}

func (p *Provider) Open(ctx context.Context, r githost.Repo) ([]githost.ChangeRequest, githost.Status) {
	prs, s := p.client.OpenPulls(ctx, Repo(r))
	return toChangeRequests(prs), toStatus(s)
}

func (p *Provider) ChangeRequestURL(r githost.Repo, number int) string {
	return fmt.Sprintf("https://%s/%s/pull/%d", r.Host, Repo(r).Path(), number)
}

func (p *Provider) RepoURL(r githost.Repo) string {
	return fmt.Sprintf("https://%s/%s", r.Host, Repo(r).Path())
}

func (p *Provider) BranchURL(r githost.Repo, branch string) string {
	return p.RepoURL(r) + "/tree/" + githost.RefPath(branch)
}

// pullRequestPath matches /{owner}/{repo}/pull/{number} with GitHub's login and repo-name
// characters.
var pullRequestPath = regexp.MustCompile(`^/[\w.-]+/[\w.-]+/pull/[0-9]+$`)

func (p *Provider) IsChangeRequestURL(ctx context.Context, u *url.URL) bool {
	return u.Scheme == "https" && p.Claims(ctx, u.Host) && pullRequestPath.MatchString(u.Path)
}

// ParseLink reads an issue or pull request link offline: board renders call it, so it only trusts
// hosts already known and never runs `gh`.
func (p *Provider) ParseLink(raw string) (githost.Link, bool) {
	u, err := url.Parse(strings.TrimSpace(raw))
	if err != nil || u.Scheme != "https" || u.Host == "" || !p.knownHost(u.Host) {
		return githost.Link{}, false
	}
	l, ok := parseGitHubPath(u)
	if !ok || l.Number <= 0 {
		return githost.Link{}, false
	}
	kind := githost.LinkIssue
	if !l.Issue {
		kind = githost.LinkChangeRequest
	}
	return githost.Link{Provider: ProviderID, Kind: kind, Ref: l.Repo.Name + "#" + strconv.Itoa(l.Number)}, true
}

// toStatus arms RateLimited on the statuses the per-repo breaker arms on.
func toStatus(s Status) githost.Status {
	return githost.Status{
		Kind: s.Kind, Path: s.Path, Version: s.Version, Host: s.Host, Account: s.Account,
		Probed: s.Probed, Reason: s.Reason, RateLimited: isRateLimited(s), ResetAt: s.ResetAt, Gone: s.Gone,
	}
}

func toChangeRequests(prs []PR) []githost.ChangeRequest {
	if prs == nil {
		return nil
	}
	out := make([]githost.ChangeRequest, 0, len(prs))
	for _, p := range prs {
		out = append(out, githost.ChangeRequest{
			Number: p.Number, Title: p.Title, URL: p.URL, State: p.State, HeadRef: p.HeadRef, HeadSha: p.HeadSha,
			HeadOwner: p.HeadRepoOwner, BaseRef: p.BaseRef, UpdatedAt: p.UpdatedAt,
			NodeID: p.NodeID, Draft: p.Draft, ReviewDecision: p.ReviewDecision, ChecksState: p.ChecksState,
			CommentCount: p.CommentCount, Assignees: p.Assignees, Mergeable: p.Mergeable, AutoMerge: p.AutoMerge,
		})
	}
	return out
}

func (p *Provider) Page(ctx context.Context, r githost.Repo, cursor string, first int) (githost.ChangeRequestPage, githost.Status) {
	pg, s := p.client.PullsPage(ctx, Repo(r), cursor, first)
	return githost.ChangeRequestPage{
		Items: toChangeRequests(pg.Items), EndCursor: pg.EndCursor, HasNext: pg.HasNext,
		RateLimit: githost.RateLimit{Remaining: pg.Remaining, ResetAt: pg.RateLimitResetAt},
	}, toStatus(s)
}

func (p *Provider) Probe(ctx context.Context, r githost.Repo, etag string) (bool, string, githost.Status) {
	changed, newETag, s := p.client.Probe(ctx, Repo(r), etag)
	return changed, newETag, toStatus(s)
}

func (p *Provider) Checks(ctx context.Context, r githost.Repo, nodeIDs []string) ([]githost.ChangeRequest, githost.Status) {
	prs, s := p.client.PullsByNodeID(ctx, Repo(r), nodeIDs)
	return toChangeRequests(prs), toStatus(s)
}

func (p *Provider) ReviewTarget(ctx context.Context, r githost.Repo, number int) (githost.ReviewTarget, githost.Status) {
	pr, s := p.client.PullForReview(ctx, Repo(r), number)
	return githost.ReviewTarget{Title: pr.Title, State: pr.State, HeadSha: pr.HeadSha, Author: pr.Author}, toStatus(s)
}

func (p *Provider) SubmitReview(ctx context.Context, r githost.Repo, number int, rv githost.Review) githost.Status {
	return toStatus(p.client.SubmitReview(ctx, Repo(r), number, rv.Event, rv.Body, rv.CommitSHA))
}

func (p *Provider) Comment(ctx context.Context, r githost.Repo, number int, body string) githost.Status {
	return toStatus(p.client.CommentOnPull(ctx, Repo(r), number, body))
}

func (p *Provider) CommentOnLines(ctx context.Context, r githost.Repo, number int, c githost.LineComment) githost.Status {
	return toStatus(p.client.CommentOnLines(ctx, Repo(r), number, c.Path, c.Start, c.End, c.CommitSHA, c.Body))
}

func (p *Provider) Setup() clisetup.Setup {
	return clisetup.Setup{
		DocsURL: "https://cli.github.com",
		Steps: []clisetup.Step{
			{Purpose: clisetup.PurposeInstall, Command: "brew install gh"},
			{Purpose: clisetup.PurposeLogin, Command: "gh auth login"},
			{Purpose: clisetup.PurposeCheck, Command: "gh auth status"},
		},
	}
}

func (p *Provider) CLIStatus(ctx context.Context, refresh bool) githost.Status {
	if refresh {
		p.client.discovery.Forget(primaryHost)
	}
	return toStatus(p.client.discovery.Status(ctx, primaryHost))
}
