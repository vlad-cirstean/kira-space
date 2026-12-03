package github

import (
	"context"
	"fmt"
	"net/url"
	"time"
)

// PR is one GitHub pull request, trimmed to the fields read: number, title, html_url, state, draft, merged_at,
// head.ref, head.sha, head.repo.owner.login, base.ref, updated_at.
type PR struct {
	Number  int    `json:"number"`
	Title   string `json:"title"`
	URL     string `json:"url"`
	State   string `json:"state"` // "open" | "draft" | "merged" | "closed" — derived, see deriveState.
	HeadRef string `json:"headRef"`
	HeadSha string `json:"headSha"`
	// HeadRepoOwner owns the repo HeadRef lives in (a fork differs, so a fork's "main" never badges an unrelated local branch).
	// Empty when head.repo is null (fork deleted): not a same-owner match.
	HeadRepoOwner string `json:"headRepoOwner"`
	BaseRef       string `json:"baseRef"`
	UpdatedAt     int64  `json:"updatedAt"` // Unix milliseconds.
	// NodeID, Draft, ReviewDecision and ChecksState are read by the sync queries only.
	NodeID         string `json:"nodeId,omitempty"`
	Draft          bool   `json:"draft,omitempty"`
	ReviewDecision string `json:"reviewDecision,omitempty"`
	ChecksState    string `json:"checksState,omitempty"`
	// CommentCount and Assignees are read by the sync queries only.
	CommentCount *int     `json:"commentCount,omitempty"`
	Assignees    []string `json:"assignees,omitempty"`
	// Mergeable and AutoMerge are read by the sync queries only, for open pull requests.
	Mergeable string `json:"mergeable,omitempty"`
	AutoMerge bool   `json:"autoMerge,omitempty"`
}

// rawPull is the REST response shape as sent; PR is the only exported shape.
type rawPull struct {
	Number int     `json:"number"`
	Title  string  `json:"title"`
	URL    string  `json:"html_url"`
	State  string  `json:"state"`
	Draft  bool    `json:"draft"`
	Merged *string `json:"merged_at"`
	Head   struct {
		Ref string `json:"ref"`
		Sha string `json:"sha"`
		// Repo is a pointer: head.repo is null once the source repo is deleted.
		Repo *struct {
			Owner struct {
				Login string `json:"login"`
			} `json:"owner"`
		} `json:"repo"`
	} `json:"head"`
	Base struct {
		Ref string `json:"ref"`
	} `json:"base"`
	UpdatedAt string `json:"updated_at"`
}

// deriveState maps GitHub's open/closed `state` plus merged_at and draft to merged, draft, open or closed;
// merged_at wins over everything.
func deriveState(state string, draft bool, mergedAt *string) string {
	switch {
	case mergedAt != nil && *mergedAt != "":
		return "merged"
	case state == "open" && draft:
		return "draft"
	case state == "open":
		return "open"
	default:
		return "closed"
	}
}

func (p rawPull) toPR() PR {
	var updatedAtMillis int64
	if t, err := time.Parse(time.RFC3339, p.UpdatedAt); err == nil {
		updatedAtMillis = t.UnixMilli()
	}
	var headRepoOwner string
	if p.Head.Repo != nil {
		headRepoOwner = p.Head.Repo.Owner.Login
	}
	return PR{
		Number:        p.Number,
		Title:         p.Title,
		URL:           p.URL,
		State:         deriveState(p.State, p.Draft, p.Merged),
		HeadRef:       p.Head.Ref,
		HeadSha:       p.Head.Sha,
		HeadRepoOwner: headRepoOwner,
		BaseRef:       p.Base.Ref,
		UpdatedAt:     updatedAtMillis,
		Draft:         p.Draft && p.State == "open" && (p.Merged == nil || *p.Merged == ""),
	}
}

func toPRs(raw []rawPull) []PR {
	out := make([]PR, 0, len(raw))
	for _, r := range raw {
		out = append(out, r.toPR())
	}
	return out
}

// PullsForCommit reads `repos/{owner}/{repo}/commits/{sha}/pulls?per_page=10`, the one lookup that finds a PR opened from a fork
// (PullsForBranch cannot).
func (c *Client) PullsForCommit(ctx context.Context, repo Repo, sha string) ([]PR, Status) {
	var raw []rawPull
	// sha is client-supplied and `gh api` parses path as a URL, so "?", "#" or "../" would reshape the request;
	// PathEscape keeps it one segment.
	path := fmt.Sprintf("repos/%s/commits/%s/pulls?per_page=10", repo.Path(), url.PathEscape(sha))
	status := c.get(ctx, repo, path, &raw)
	if !status.OK() {
		return nil, status
	}
	return toPRs(raw), status
}

// PullsForBranch reads `repos/{owner}/{repo}/pulls?head={owner}:{branch}&state=all&sort=updated&direction=desc&per_page=5`;
// state=all reports a PR that has since closed.
func (c *Client) PullsForBranch(ctx context.Context, repo Repo, branch string) ([]PR, Status) {
	var raw []rawPull
	// QueryEscape both halves of owner:branch: "feature/a+b" decoded server-side as "feature/a b" and reported no PR.
	// The literal ":" of head= stays outside.
	path := fmt.Sprintf("repos/%s/pulls?head=%s:%s&state=all&sort=updated&direction=desc&per_page=5",
		repo.Path(), url.QueryEscape(repo.Owner), url.QueryEscape(branch))
	status := c.get(ctx, repo, path, &raw)
	if !status.OK() {
		return nil, status
	}
	return toPRs(raw), status
}

// maxSnapshotPages caps the open-PR snapshot at 300 PRs (3 pages of 100); the rate-limit arithmetic assumes it.
const maxSnapshotPages = 3

// OpenPulls is the repo-wide open-PR snapshot (`pulls?state=open&sort=updated&direction=desc&per_page=100&page={1..3}`), stopping at the first short page.
// No `--paginate` (output shape varies by version) and no `--jq` (a second language to maintain).
func (c *Client) OpenPulls(ctx context.Context, repo Repo) ([]PR, Status) {
	const perPage = 100
	var all []PR
	for page := 1; page <= maxSnapshotPages; page++ {
		var raw []rawPull
		path := fmt.Sprintf("repos/%s/pulls?state=open&sort=updated&direction=desc&per_page=%d&page=%d",
			repo.Path(), perPage, page)
		status := c.get(ctx, repo, path, &raw)
		if !status.OK() {
			if page == 1 {
				return nil, status
			}
			// A later page failing after one succeeded returns what was fetched: fail open, so a GitHub hiccup never blocks git.
			return all, Status{Kind: KindOK, Host: repo.Host}
		}
		all = append(all, toPRs(raw)...)
		if len(raw) < perPage {
			break
		}
	}
	return all, Status{Kind: KindOK, Host: repo.Host}
}
