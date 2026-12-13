package ade

import (
	"context"
	"net/url"
	"path"
	"regexp"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// Link recognition rules for the link strip live here only; the frontend sends text.

// Refusal causes of parseLinkText and classifyLink; links.go words them.
const (
	linkErrOneLink    = "oneLink"
	linkErrNotLink    = "notLink"
	linkErrNotTracker = "notTracker"
	// linkErrAlreadyUsed refuses EditLink when another row holds the URL.
	linkErrAlreadyUsed = "alreadyLinked"
)

var markdownLinkRe = regexp.MustCompile(`^\[([^\]]*)\]\(([^()\s]+)\)$`)

var jiraKeyInURLRe = regexp.MustCompile(`[A-Z][A-Z0-9]+-\d+`)

// parsedLink is a line split into title and link; URL is empty for a words-only line, then Words
// holds the text.
type parsedLink struct {
	Title, URL, Words string
}

func httpURL(raw string) (*url.URL, bool) {
	u, err := url.Parse(raw)
	if err != nil || (u.Scheme != "http" && u.Scheme != "https") || u.Host == "" {
		return nil, false
	}
	return u, true
}

func httpURLOK(raw string) bool {
	_, ok := httpURL(raw)
	return ok
}

// parseLinkText reads `[title](url)`, `title url`, `url title` or a bare url; two links give
// linkErrOneLink. norm (nil: none) rewrites each candidate token to its canonical link first.
func parseLinkText(text string, norm func(string) string) (p parsedLink, errCode string) {
	if norm == nil {
		norm = func(s string) string { return s }
	}
	text = strings.TrimSpace(text)
	if m := markdownLinkRe.FindStringSubmatch(text); m != nil {
		if u := norm(m[2]); httpURLOK(u) {
			return parsedLink{Title: strings.TrimSpace(m[1]), URL: u}, ""
		}
	}
	var rest []string
	for _, tok := range strings.Fields(text) {
		bare := norm(strings.TrimSuffix(strings.TrimPrefix(tok, "<"), ">"))
		if httpURLOK(bare) {
			if p.URL != "" {
				return parsedLink{}, linkErrOneLink
			}
			p.URL = bare
			continue
		}
		rest = append(rest, tok)
	}
	if p.URL == "" {
		return parsedLink{Words: text}, ""
	}
	p.Title = strings.Trim(strings.Join(rest, " "), "-–—:| <>")
	return p, ""
}

// Link categories (wire values, link strip sections).
const (
	linkCatChangeRequest = "changeRequest"
	linkCatIssue         = "issue"
	linkCatBranch        = "branch"
	linkCatDeployment    = "deployment"
	linkCatDocs          = "docs"
	linkCatChat          = "chat"
	linkCatDesign        = "design"
	linkCatOther         = "other"
)

// linkHostRule maps an exact host or dot-suffix (".slack.com") to a category.
type linkHostRule struct {
	host, suffix, category string
}

var linkHostRules = []linkHostRule{
	{host: "docs.google.com", category: linkCatDocs},
	{host: "paper.dropbox.com", category: linkCatDocs},
	{host: "notion.so", category: linkCatDocs}, {suffix: ".notion.so", category: linkCatDocs},
	{suffix: ".notion.site", category: linkCatDocs},
	{suffix: ".sharepoint.com", category: linkCatDocs},
	{suffix: ".readthedocs.io", category: linkCatDocs}, {suffix: ".gitbook.io", category: linkCatDocs},
	{host: "slack.com", category: linkCatChat}, {suffix: ".slack.com", category: linkCatChat},
	{host: "teams.microsoft.com", category: linkCatChat}, {host: "teams.live.com", category: linkCatChat},
	{host: "discord.com", category: linkCatChat}, {host: "discord.gg", category: linkCatChat},
	{host: "figma.com", category: linkCatDesign}, {suffix: ".figma.com", category: linkCatDesign},
	{host: "miro.com", category: linkCatDesign}, {suffix: ".miro.com", category: linkCatDesign},
}

var docExts = []string{".md", ".mdx", ".pdf", ".doc", ".docx", ".rst", ".adoc", ".txt"}

// hostCategory returns a lowercased host's category, "" when none.
func hostCategory(host string) string {
	host = strings.TrimPrefix(strings.ToLower(host), "www.")
	for _, r := range linkHostRules {
		if r.host != "" && host == r.host || r.suffix != "" && strings.HasSuffix(host, r.suffix) {
			return r.category
		}
	}
	return ""
}

// linkCategory files a link under a link strip section; only kind link uses the host table.
func linkCategory(kind, rawURL string) string {
	switch kind {
	case model.AdeArtifactChangeRequest:
		return linkCatChangeRequest
	case model.AdeArtifactIssue:
		return linkCatIssue
	case artifactBranch:
		return linkCatBranch
	case model.AdeArtifactDeployment:
		return linkCatDeployment
	case model.AdeArtifactDoc:
		return linkCatDocs
	}
	if u, ok := httpURL(rawURL); ok {
		if c := hostCategory(u.Hostname()); c != "" {
			return c
		}
	}
	return linkCatOther
}

// isDocURL applies the doc table; codeHost reports whether a code-host provider claims u's host.
func isDocURL(u *url.URL, codeHost bool) bool {
	host := strings.ToLower(u.Hostname())
	if hostCategory(host) == linkCatDocs {
		return true
	}
	if strings.HasSuffix(host, ".atlassian.net") && strings.HasPrefix(u.Path, "/wiki/") {
		return true
	}
	if strings.HasPrefix(host, "confluence.") {
		return true
	}
	if codeHost {
		for _, seg := range strings.Split(u.Path, "/") {
			if seg == "wiki" {
				return true
			}
		}
	}
	ext := strings.ToLower(path.Ext(u.Path))
	for _, e := range docExts {
		if ext == e {
			return true
		}
	}
	return false
}

const (
	linkOriginNone = ""
	linkOriginJira = "jira"
	linkOriginHost = "host"
)

type linkClass struct {
	Kind   string
	Ref    string
	Origin string
	URL    string
	Title  string // given title, else ""
}

// localLinkKind applies the rules needing no ctx or network: Jira ref, Jira-host key, code host
// issue or change request.
func (b *TaskBoard) localLinkKind(task model.AdeTask, raw string, u *url.URL) (linkClass, bool) {
	if ref, ok := ParseJiraRef(raw); ok {
		return linkClass{Kind: model.AdeArtifactIssue, Ref: ref.Key, Origin: linkOriginJira}, true
	}
	if task.JiraURL != "" {
		if ju, ok := httpURL(task.JiraURL); ok && ju.Host == u.Host {
			if key := jiraKeyInURLRe.FindString(u.Path + "?" + u.RawQuery); key != "" {
				return linkClass{Kind: model.AdeArtifactIssue, Ref: key, Origin: linkOriginJira}, true
			}
		}
	}
	if l := b.hostLink(raw); l != nil {
		return linkClass{Kind: l.Kind, Ref: l.Ref, Origin: linkOriginHost}, true
	}
	return linkClass{}, false
}

// classifyLink applies the recognition rules, first match wins; non-key words give linkErrNotLink.
func (b *TaskBoard) classifyLink(ctx context.Context, task model.AdeTask, p parsedLink) (linkClass, string) {
	if p.URL == "" {
		if ref, ok := ParseJiraRef(p.Words); ok {
			return linkClass{Kind: model.AdeArtifactIssue, Ref: ref.Key, Origin: linkOriginJira}, ""
		}
		return linkClass{}, linkErrNotLink
	}
	c := linkClass{Kind: model.AdeArtifactLink, URL: p.URL, Title: p.Title}
	u, _ := httpURL(p.URL)
	// First, so a host `gh` has a login for is known to the offline reader below.
	var bl githost.BranchLink
	var blOK bool
	if reg := b.hostRegistry(); reg != nil {
		_, _, bl, blOK = reg.ParseBranchLink(ctx, p.URL)
	}
	if lc, ok := b.localLinkKind(task, p.URL, u); ok {
		lc.URL, lc.Title = p.URL, p.Title
		return lc, ""
	}
	if blOK && bl.Number == 0 && !bl.Issue && bl.TreePath != "" {
		c.Kind, c.Ref = artifactBranch, bl.TreePath
		return c, ""
	}
	codeHost := false
	if reg := b.hostRegistry(); reg != nil {
		for _, prov := range reg.All() {
			if prov.Claims(ctx, u.Hostname()) {
				codeHost = true
				break
			}
		}
	}
	if isDocURL(u, codeHost) {
		c.Kind = model.AdeArtifactDoc
	}
	return c, ""
}
