package azure

import (
	"context"
	"strconv"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
)

// Azure stamps no "updated" on a pull request: Page orders by id and UpdatedAt is creation time;
// the delta walk stops at its watermark.

// Page reads pull requests, closed included, newest created first; cursor is a skip offset.
func (p *Provider) Page(ctx context.Context, r githost.Repo, cursor string, first int) (githost.ChangeRequestPage, githost.Status) {
	skip := 0
	if cursor != "" {
		n, err := strconv.Atoi(cursor)
		if err != nil || n < 0 {
			return githost.ChangeRequestPage{}, status("", githost.KindForbidden, "invalid page cursor")
		}
		skip = n
	}
	if first <= 0 || first > listPage {
		first = listPage
	}
	raw, st := p.client.prList(ctx, r, "--status", "all", "--top", strconv.Itoa(first), "--skip", strconv.Itoa(skip))
	if !st.OK() {
		return githost.ChangeRequestPage{}, st
	}
	items := mapPRs(r, raw)
	for i := range items {
		if items[i].State == "open" {
			items[i].ChecksState = "EXPECTED"
		}
	}
	return githost.ChangeRequestPage{
		Items: items, EndCursor: strconv.Itoa(skip + len(raw)), HasNext: len(raw) == first,
	}, st
}

// Probe reads the newest pull request id; Azure has no rate limit or conditional request, so one
// spawn is the probe.
func (p *Provider) Probe(ctx context.Context, r githost.Repo, etag string) (bool, string, githost.Status) {
	org, project, ok := split(r)
	if !ok {
		return false, "", invalidRepo(r)
	}
	var id *int
	st := p.client.callJSON(ctx, orgURL(org), false,
		argv([]string{"repos", "pr", "list"}, orgURL(org),
			"--project", project, "--repository", r.Name, "--status", "all", "--top", "1", "--query", "[0].pullRequestId"), &id)
	if !st.OK() {
		return false, "", st
	}
	newETag := "0"
	if id != nil {
		newETag = strconv.Itoa(*id)
	}
	return etag == "" || etag != newETag, newETag, st
}

// Checks returns the current state of pull requests with nodeIDs.
func (p *Provider) Checks(ctx context.Context, r githost.Repo, nodeIDs []string) ([]githost.ChangeRequest, githost.Status) {
	ids := make([]int, 0, len(nodeIDs))
	for _, s := range nodeIDs {
		if n, err := strconv.Atoi(s); err == nil && n > 0 {
			ids = append(ids, n)
		}
	}
	return p.client.checks(ctx, r, ids)
}
