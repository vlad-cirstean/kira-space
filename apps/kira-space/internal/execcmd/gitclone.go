package execcmd

import (
	"net"
	"net/url"
	"regexp"
	"strings"
)

// reGitScp is the scp-like spelling `[user@]host:path`; the path never starts with `:`, so
// `ext::cmd` fails, and a one-letter host (a drive) is not a host.
var reGitScp = regexp.MustCompile(`^(?:[A-Za-z0-9_.-]+@)?([A-Za-z0-9][A-Za-z0-9.-]+):([A-Za-z0-9_.~/][A-Za-z0-9_.~/-]*)$`)

// gitClone classifies `clone [FLAG...] URL [NAME]`: a remote the agent names, so the scheme list is
// closed (no file:, ext::, local path); flags pass except gitDeniedFlags.
func gitClone(g *GitCmd, rest []string) error {
	a, err := g.parseFlags("clone", rest)
	if err != nil {
		return err
	}
	rest = a.pos
	if len(rest) < 1 || len(rest) > 2 {
		return gitRefuse("git clone takes URL [NAME]; attach flag values with =, as --depth=1")
	}
	host, repo, err := cloneSource(rest[0])
	if err != nil {
		return err
	}
	name := repo[strings.LastIndex(repo, "/")+1:]
	if len(rest) == 2 {
		name = rest[1]
	}
	if CheckGitName("clone folder", name) != nil || strings.Contains(name, "/") {
		return gitRefuse("clone folder %q is not a valid name; pass NAME", name)
	}
	g.URL, g.Target, g.Path = rest[0], host+"/"+repo, name
	g.set(GitClone, Write)
	return nil
}

// cloneSource splits a clone URL into its host and `owner/repo` path.
func cloneSource(raw string) (host, repo string, err error) {
	if raw == "" || strings.ContainsFunc(raw, func(r rune) bool { return r <= ' ' || r == 0x7f }) {
		return "", "", gitRefuse("clone URL %q is not accepted", raw)
	}
	if strings.Contains(raw, "://") {
		u, perr := url.ParseRequestURI(raw)
		if perr != nil || u.Hostname() == "" {
			return "", "", gitRefuse("clone URL %q is not accepted", raw)
		}
		if _, hasPw := u.User.Password(); hasPw {
			return "", "", gitRefuse("clone URL holds a password: git uses the stored credentials")
		}
		host = strings.ToLower(u.Hostname())
		switch u.Scheme {
		case "https", "ssh":
		case "http":
			if !loopbackHost(host) {
				return "", "", gitRefuse("clone over http is allowed for localhost only; use https")
			}
		default:
			return "", "", gitRefuse("clone scheme %q is not accepted: use https, ssh or host:path", u.Scheme)
		}
		return host, cleanRepoPath(u.Path), nil
	}
	m := reGitScp.FindStringSubmatch(raw)
	if m == nil || strings.EqualFold(m[1], "file") {
		return "", "", gitRefuse("clone URL %q is not accepted: use https, ssh or host:path, never a local path", raw)
	}
	return strings.ToLower(m[1]), cleanRepoPath(m[2]), nil
}

func cleanRepoPath(p string) string {
	return strings.TrimSuffix(strings.Trim(p, "/"), ".git")
}

func loopbackHost(h string) bool {
	if h == "localhost" {
		return true
	}
	ip := net.ParseIP(h)
	return ip != nil && ip.IsLoopback()
}
