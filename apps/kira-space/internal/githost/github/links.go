package github

import (
	"context"
	"fmt"
	"net/url"
	"regexp"
	"strconv"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
)

var (
	_ githost.ChangeRequestLinks = (*Provider)(nil)
	_ githost.LinkForms          = (*Provider)(nil)
	_ githost.LinkDetails        = (*Provider)(nil)
)

var linkNamePattern = regexp.MustCompile(`^[\w.-]+$`)

// pullTabs are the tabs GitHub serves under a pull request; true when the tab takes sub-paths.
var pullTabs = map[string]bool{"files": true, "commits": true, "checks": false, "changes": true}

var shortRefPattern = regexp.MustCompile(`^([\w.-]+)/([\w.-]+)#(\d+)$`)

// hostPrefixPattern is an optional scheme and www before github.com, any case.
var hostPrefixPattern = regexp.MustCompile(`(?i)^(?:https?://)?(?:www\.)?github\.com/`)

// ExpandLink rewrites scheme-less and www spellings and the owner/name#n short reference to
// https://github.com/...; a short reference names an issue, GitHub redirects a pull request.
func (p *Provider) ExpandLink(s string) (string, bool) {
	if m := shortRefPattern.FindStringSubmatch(s); m != nil {
		return fmt.Sprintf("https://%s/%s/%s/issues/%s", primaryHost, m[1], m[2], m[3]), true
	}
	if loc := hostPrefixPattern.FindStringIndex(s); loc != nil {
		return "https://" + primaryHost + "/" + s[loc[1]:], true
	}
	return "", false
}

// claimsLink is Claims plus the hosts `gh` has a login for, from what is cached: link readers are
// offline, so a host not yet listed starts one background `gh auth status` and reads as unclaimed
// until it lands.
func (p *Provider) claimsLink(ctx context.Context, host string) bool {
	if p.Claims(ctx, host) {
		return true
	}
	p.client.discovery.WarmConfiguredHosts()
	return p.knownHost(host)
}

// knownHost is claimsLink from what is already cached: board renders must never spawn `gh`.
func (p *Provider) knownHost(host string) bool {
	if strings.EqualFold(host, primaryHost) {
		return true
	}
	for _, h := range append(p.client.Hosts(context.Background()), p.client.discovery.PeekConfiguredHosts()...) {
		if strings.EqualFold(h, host) {
			return true
		}
	}
	return false
}

// splitLink reads raw as an https link and its /owner/name/{pull|issues|tree}/... path.
func splitLink(raw string) (host string, link githost.BranchLink, ok bool) {
	u, err := url.Parse(strings.TrimSpace(raw))
	if err != nil || u.Scheme != "https" || u.Host == "" {
		return "", githost.BranchLink{}, false
	}
	link, ok = parseGitHubPath(u)
	return u.Host, link, ok
}

// ParseBranchLink reads a pull, tree or issue link on a claimed host, ignoring query, fragment and
// one trailing slash.
func (p *Provider) ParseBranchLink(ctx context.Context, raw string) (githost.BranchLink, bool) {
	host, link, ok := splitLink(raw)
	if !ok || !p.claimsLink(ctx, host) {
		return githost.BranchLink{}, false
	}
	return link, true
}

// parseGitHubPath reads /owner/name/{pull|issues|tree}/... of u; the host is the caller's to check.
func parseGitHubPath(u *url.URL) (githost.BranchLink, bool) {
	var segs []string
	for _, s := range strings.Split(strings.TrimPrefix(u.EscapedPath(), "/"), "/") {
		d, err := url.PathUnescape(s)
		if err != nil {
			return githost.BranchLink{}, false
		}
		segs = append(segs, d)
	}
	if n := len(segs); n > 0 && segs[n-1] == "" {
		segs = segs[:n-1]
	}
	if len(segs) < 4 {
		return githost.BranchLink{}, false
	}
	owner, name := segs[0], strings.TrimSuffix(segs[1], ".git")
	if !linkNamePattern.MatchString(owner) || !linkNamePattern.MatchString(name) {
		return githost.BranchLink{}, false
	}
	link := githost.BranchLink{Repo: githost.Repo{Host: u.Host, Owner: owner, Name: name}}
	rest := segs[3:]
	switch segs[2] {
	case "pull", "issues":
		n, err := strconv.Atoi(rest[0])
		if err != nil || n <= 0 || !digitsOnly(rest[0]) {
			return githost.BranchLink{}, false
		}
		if segs[2] == "issues" {
			if len(rest) != 1 {
				return githost.BranchLink{}, false
			}
			link.Issue = true
		} else if !validPullTail(rest[1:]) {
			return githost.BranchLink{}, false
		}
		link.Number = n
	case "tree":
		for _, s := range rest {
			if s == "" {
				return githost.BranchLink{}, false
			}
		}
		link.TreePath = strings.Join(rest, "/")
	default:
		return githost.BranchLink{}, false
	}
	return link, true
}

// validPullTail accepts nothing, or a known tab with sub-paths only where it takes them.
func validPullTail(tail []string) bool {
	if len(tail) == 0 {
		return true
	}
	deeper, known := pullTabs[tail[0]]
	if !known || (len(tail) > 1 && !deeper) {
		return false
	}
	for _, s := range tail[1:] {
		if s == "" {
			return false
		}
	}
	return true
}

func digitsOnly(s string) bool {
	for _, r := range s {
		if r < '0' || r > '9' {
			return false
		}
	}
	return s != ""
}

type rawPullHead struct {
	rawPull
	User *struct {
		Login string `json:"login"`
	} `json:"user"`
}

// PullHead reads one pull request once.
func (c *Client) PullHead(ctx context.Context, repo Repo, number int) (PR, string, Status) {
	var raw rawPullHead
	status := c.get(ctx, repo, fmt.Sprintf("repos/%s/pulls/%d", repo.Path(), number), &raw)
	if !status.OK() {
		return PR{}, "", status
	}
	var author string
	if raw.User != nil {
		author = raw.User.Login
	}
	return raw.toPR(), author, status
}

func (p *Provider) ChangeRequestHead(ctx context.Context, r githost.Repo, number int) (githost.ChangeRequestHead, githost.Status) {
	pr, author, s := p.client.PullHead(ctx, Repo(r), number)
	if !s.OK() {
		return githost.ChangeRequestHead{}, toStatus(s)
	}
	return githost.ChangeRequestHead{ChangeRequest: toChangeRequests([]PR{pr})[0], Author: author}, toStatus(s)
}

func (p *Provider) ChangeRequestRef(number int) string {
	return fmt.Sprintf("refs/pull/%d/head", number)
}

// ParseChangeRequestLink reads a pull request link only.
func (p *Provider) ParseChangeRequestLink(ctx context.Context, raw string) (githost.Repo, int, bool) {
	l, ok := p.ParseBranchLink(ctx, raw)
	if !ok || l.Number <= 0 || l.Issue {
		return githost.Repo{}, 0, false
	}
	return l.Repo, l.Number, true
}

type rawIssue struct {
	Title       string `json:"title"`
	HTMLURL     string `json:"html_url"`
	PullRequest *struct {
	} `json:"pull_request"`
}

// IssueDetail reads one issue or pull request through the issues endpoint, which serves both.
func (c *Client) IssueDetail(ctx context.Context, repo Repo, number int) (githost.LinkDetail, Status) {
	var raw rawIssue
	status := c.get(ctx, repo, fmt.Sprintf("repos/%s/issues/%d", repo.Path(), number), &raw)
	if !status.OK() {
		return githost.LinkDetail{}, status
	}
	return githost.LinkDetail{URL: raw.HTMLURL, Title: raw.Title, ChangeRequest: raw.PullRequest != nil}, status
}

func (p *Provider) LinkDetail(ctx context.Context, r githost.Repo, number int) (githost.LinkDetail, githost.Status) {
	d, s := p.client.IssueDetail(ctx, Repo(r), number)
	return d, toStatus(s)
}
