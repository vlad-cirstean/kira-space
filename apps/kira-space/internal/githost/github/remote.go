package github

import (
	"net/url"
	"strings"
)

// Repo is one GitHub or GHES repository; Host distinguishes github.com from a GHES hostname.
type Repo struct {
	Host  string
	Owner string
	Name  string
}

// Path returns "owner/repo" for `gh api` REST paths.
func (r Repo) Path() string { return url.PathEscape(r.Owner) + "/" + url.PathEscape(r.Name) }

// trimGitSuffix strips a trailing ".git", which any remote form may carry.
func trimGitSuffix(s string) string {
	return strings.TrimSuffix(s, ".git")
}

// ParseRemote accepts https://, http://, ssh://[user@]host[:port]/, git:// URLs and scp-like git@host:owner/repo(.git).
// Paths without exactly two non-empty segments (nested GitLab groups, a bare host) are rejected.
func ParseRemote(url string) (Repo, bool) {
	url = strings.TrimSpace(url)
	switch {
	case strings.HasPrefix(url, "https://"):
		return parseURLForm(url[len("https://"):])
	case strings.HasPrefix(url, "http://"):
		return parseURLForm(url[len("http://"):])
	case strings.HasPrefix(url, "ssh://"):
		return parseSSHURLForm(url[len("ssh://"):])
	case strings.HasPrefix(url, "git://"):
		return parseURLForm(url[len("git://"):])
	default:
		return parseSCPForm(url)
	}
}

// parseURLForm parses "host/owner/repo(.git)", an https://, http:// or git:// URL with its scheme stripped.
func parseURLForm(rest string) (Repo, bool) {
	rest = strings.SplitN(rest, "?", 2)[0]
	rest = strings.SplitN(rest, "#", 2)[0]
	slash := strings.IndexByte(rest, '/')
	if slash < 0 {
		return Repo{}, false
	}
	host := rest[:slash]
	if at := strings.LastIndexByte(host, '@'); at >= 0 {
		host = host[at+1:]
	}
	if host == "" {
		return Repo{}, false
	}
	return finishParse(host, rest[slash+1:])
}

// parseSSHURLForm parses "[user@]host[:port]/owner/repo(.git)": ssh:// uses a "/" path separator and an optional ":port".
func parseSSHURLForm(rest string) (Repo, bool) {
	rest = strings.SplitN(rest, "?", 2)[0]
	slash := strings.IndexByte(rest, '/')
	if slash < 0 {
		return Repo{}, false
	}
	authority := rest[:slash]
	if at := strings.LastIndexByte(authority, '@'); at >= 0 {
		authority = authority[at+1:]
	}
	if colon := strings.IndexByte(authority, ':'); colon >= 0 {
		authority = authority[:colon]
	}
	if authority == "" {
		return Repo{}, false
	}
	return finishParse(authority, rest[slash+1:])
}

// parseSCPForm parses "[user@]host:owner/repo(.git)", git's scp-like form with no "://". A query or fragment is dropped.
func parseSCPForm(s string) (Repo, bool) {
	s = strings.SplitN(s, "?", 2)[0]
	s = strings.SplitN(s, "#", 2)[0]
	at := strings.LastIndexByte(s, '@')
	if at >= 0 {
		s = s[at+1:]
	}
	colon := strings.IndexByte(s, ':')
	if colon < 0 {
		return Repo{}, false
	}
	host := s[:colon]
	if host == "" || strings.Contains(host, "/") {
		return Repo{}, false
	}
	return finishParse(host, s[colon+1:])
}

// finishParse resolves path into (owner, repo), trimming ".git" off the repo only; the segment count rejects nested paths and a bare host.
func finishParse(host, path string) (Repo, bool) {
	path = strings.Trim(path, "/")
	if path == "" {
		return Repo{}, false
	}
	segments := strings.Split(path, "/")
	if len(segments) != 2 || segments[0] == "" || segments[1] == "" {
		return Repo{}, false
	}
	owner := segments[0]
	name := trimGitSuffix(segments[1])
	if name == "" {
		return Repo{}, false
	}
	return Repo{Host: strings.ToLower(host), Owner: owner, Name: name}, true
}
