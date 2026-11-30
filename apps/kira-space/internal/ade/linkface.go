package ade

import (
	"context"
	"net"
	"net/url"
	"strings"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/adewire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// linkface.go computes how a link row reads: host line, primary line and secondary text. It sits beside
// the classifier so the frontend parses no URL.

// Host kinds of a LinkFace.
const (
	linkHostWeb  = "web"
	linkHostCode = "code"
	linkHostRepo = "repo"
	linkHostJira = "jira"
)

// webHost is u's hostname lowercased without a leading "www.", plus a non-default port.
func webHost(u *url.URL) string {
	h := strings.TrimPrefix(strings.ToLower(u.Hostname()), "www.")
	port := u.Port()
	if port == "" || port == "80" && u.Scheme == "http" || port == "443" && u.Scheme == "https" {
		return h
	}
	return net.JoinHostPort(h, port)
}

// urlRest is what follows the shown host: URL minus scheme and host, fragment dropped, query kept,
// surrounding "/" trimmed. A code host that shows "host/owner/name" also drops that path prefix.
func urlRest(raw, shownPath string) string {
	u, ok := httpURL(raw)
	if !ok {
		return ""
	}
	p := u.EscapedPath()
	if shownPath != "" && len(p) >= len(shownPath) && strings.EqualFold(p[:len(shownPath)], shownPath) {
		p = p[len(shownPath):]
	}
	rest := strings.Trim(p, "/")
	if u.RawQuery != "" {
		rest += "?" + u.RawQuery
	}
	return strings.Trim(rest, "/")
}

// titledArtifact reports whether title is a real title: not empty and not a fallback autoLinkTitle or
// the builders put in its place (the URL, the ref, or the pasted-link name).
func (b *TaskBoard) titledArtifact(title, rawURL, ref string) bool {
	return title != "" && title != rawURL && title != ref && title != b.pastedArtifactTitle(rawURL)
}

// linkFace builds the face of one artifact. Pure string work plus provider Claims; no network.
func (b *TaskBoard) linkFace(ctx context.Context, a adewire.Artifact) adewire.LinkFace {
	f := adewire.LinkFace{}
	shownPath := ""
	if u, ok := httpURL(a.URL); ok {
		f.Host, f.HostKind = webHost(u), linkHostWeb
		if reg := b.hostRegistry(); reg != nil {
			if _, _, bl, ok := reg.ParseBranchLink(ctx, a.URL); ok && bl.Repo.Owner != "" && bl.Repo.Name != "" {
				shownPath = "/" + bl.Repo.Owner + "/" + bl.Repo.Name
				f.Host, f.HostKind = strings.ToLower(bl.Repo.Host)+shownPath, linkHostCode
			}
		}
	} else if a.Repo != "" {
		f.Host, f.HostKind = a.Repo, linkHostRepo
	} else if _, ok := ParseJiraRef(a.Ref); ok {
		f.HostKind = linkHostJira
	}
	switch {
	case a.Kind == artifactBranch:
		f.Primary, f.Mono = a.Title, true
	case a.Kind == model.AdeArtifactDeployment:
		f.Primary, f.Secondary = a.Title, a.Ref
	case b.titledArtifact(a.Title, a.URL, a.Ref):
		f.Primary, f.Secondary = a.Title, a.Ref
	case a.Ref != "":
		f.Primary, f.Mono = a.Ref, true
	case f.HostKind == linkHostWeb || f.HostKind == linkHostCode:
		f.Primary, f.Mono = urlRest(a.URL, shownPath), true
		if f.Primary == "" {
			f.Primary = "/"
		}
	default:
		f.Primary = a.Title
		if f.Primary == "" {
			f.Primary = a.URL
		}
	}
	return f
}

// jiraFace is the face of the task's Jira slot: the key in data font over the tracker host.
func (b *TaskBoard) jiraFace(key, url string) adewire.LinkFace {
	f := adewire.LinkFace{Primary: key, Mono: true}
	if u, ok := httpURL(url); ok {
		f.Host, f.HostKind = webHost(u), linkHostWeb
	} else {
		f.HostKind = linkHostJira
	}
	if key == "" {
		f.Primary, f.Mono = url, false
	}
	return f
}

// withFace fills a row's category and face.
func (b *TaskBoard) withFace(ctx context.Context, a adewire.Artifact) adewire.Artifact {
	a.Category = linkCategory(a.Kind, a.URL)
	a.Face = b.linkFace(ctx, a)
	return a
}
