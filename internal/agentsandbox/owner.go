package agentsandbox

import (
	"fmt"
	"net"
	"slices"
	"strings"
)

// NetworkMode is the owner's network choice: everything (on), the model API only (off), or the
// model API plus the owner's hosts (allowlist).
type NetworkMode string

const (
	NetworkOn        NetworkMode = "on"
	NetworkOff       NetworkMode = "off"
	NetworkAllowlist NetworkMode = "allowlist"
)

// Host list limits: the proxy admits port 443 only.
const (
	MaxHosts   = 64
	maxHostLen = 253
)

// Owner is the one sandbox setting of a task, shared by every agent that runs in it. Kira adds no
// rule beyond it.
type Owner struct {
	Access  Access
	Harden  bool
	Network NetworkMode
	// Hosts are exact hosts or "*.domain" suffixes; read only when Network is allowlist.
	Hosts []string
}

// Places are the folders a launch hands the resolver.
type Places struct {
	// Worktrees are the launch's folders: written with write access, read with read access.
	Worktrees []string
	// TaskFolder is the task's files folder; always writable.
	TaskFolder string
	// TaskWorktrees is the folder the task's own worktrees are created under.
	TaskWorktrees string
	// GitRoots are the roots of the task's repos; with write access the run writes their git
	// common dirs, so git worktree add and remove work in every repo of the task.
	GitRoots []string
	// DenyWrite are Kira's derived task files.
	DenyWrite []string
	// CloneRoot is read only: a clone's config steers git outside the sandbox.
	CloneRoot string
}

// Normalized maps an unknown access to off, an unknown network to on and cleans the host list.
func (o Owner) Normalized() Owner {
	switch o.Access {
	case AccessWrite, AccessRead:
	default:
		o.Access = AccessOff
	}
	switch o.Network {
	case NetworkOff, NetworkAllowlist:
	default:
		o.Network = NetworkOn
	}
	hosts := make([]string, 0, len(o.Hosts))
	for _, h := range o.Hosts {
		if h = strings.ToLower(strings.TrimSpace(h)); h != "" && !slices.Contains(hosts, h) {
			hosts = append(hosts, h)
		}
	}
	o.Hosts = hosts
	return o
}

// Hardened reports whether the owner's extra denies apply; they need a sandbox.
func (o Owner) Hardened() bool { return o.Harden && o.Normalized().Access != AccessOff }

// OwnerPolicy turns the owner's choice and the launch's places into the policy input; false when
// the access is off (no sandbox). The caller adds the run's own files, scratch and ports.
func OwnerPolicy(o Owner, pl Places) (Input, bool) {
	o = o.Normalized()
	if o.Access == AccessOff {
		return Input{}, false
	}
	in := Input{Access: o.Access, Harden: o.Harden, Network: o.Network, Worktrees: pl.Worktrees, DenyWrite: pl.DenyWrite}
	if o.Network == NetworkAllowlist {
		in.Hosts = o.Hosts
	}
	if pl.TaskFolder != "" {
		in.Allow = append(in.Allow, pl.TaskFolder)
	}
	if pl.TaskWorktrees != "" {
		if o.Access == AccessWrite {
			in.Allow = append(in.Allow, pl.TaskWorktrees)
		} else {
			in.Read = append(in.Read, pl.TaskWorktrees)
		}
	}
	if o.Access == AccessWrite {
		in.GitRoots = pl.GitRoots
	}
	if pl.CloneRoot != "" {
		in.Read = append(in.Read, pl.CloneRoot)
	}
	return in, true
}

// ValidHosts checks an owner's host list: at most MaxHosts entries, each valid.
func ValidHosts(hosts []string) error {
	if len(hosts) > MaxHosts {
		return fmt.Errorf("at most %d hosts", MaxHosts)
	}
	for _, h := range hosts {
		if err := ValidHost(h); err != nil {
			return err
		}
	}
	return nil
}

// ValidHost accepts "example.com" (exact) or "*.example.com" (the domain and its subdomains): no
// scheme, port, path or IP address.
func ValidHost(h string) error {
	bad := func(why string) error { return fmt.Errorf("host %q: %s", h, why) }
	name, wild := strings.CutPrefix(h, "*.")
	if len(h) > maxHostLen {
		return bad("too long")
	}
	if net.ParseIP(name) != nil {
		return bad("an IP address is not allowed")
	}
	labels := strings.Split(name, ".")
	if wild && len(labels) < 2 {
		return bad("a wildcard needs a domain of two labels")
	}
	for _, l := range labels {
		if l == "" || len(l) > 63 || l[0] == '-' || l[len(l)-1] == '-' {
			return bad("not a host name")
		}
		for _, c := range l {
			if (c < 'a' || c > 'z') && (c < 'A' || c > 'Z') && (c < '0' || c > '9') && c != '-' {
				return bad("not a host name")
			}
		}
	}
	return nil
}

// SplitHosts separates owner hosts into exact names and "*." domain suffixes.
func SplitHosts(hosts []string) (exact, suffixes []string) {
	for _, h := range hosts {
		if s, ok := strings.CutPrefix(h, "*."); ok {
			suffixes = append(suffixes, s)
		} else {
			exact = append(exact, h)
		}
	}
	return exact, suffixes
}

// Coverage says per setting whether the platform enforces it or only asks the agent to comply.
type Coverage struct{ Access, Network, Harden string }

const (
	CoverageEnforced = "enforced"
	CoverageAdvisory = "advisory"
)

// Coverage: where the profile is enforced every setting is; elsewhere the agent's tool denials,
// --add-dir and the proxy environment only steer a cooperating tool.
func (s Support) Coverage() Coverage {
	v := CoverageAdvisory
	if s.Enforced {
		v = CoverageEnforced
	}
	return Coverage{Access: v, Network: v, Harden: v}
}
