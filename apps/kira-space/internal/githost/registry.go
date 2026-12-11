package githost

import (
	"context"
	"fmt"
	"log/slog"
	"net/url"
	"strings"
)

const (
	SettingAuto = "auto" // detect from the origin remote's host
	SettingOff  = "off"
)

// Registry holds the providers.
type Registry struct {
	byID map[string]Provider
	ids  []string
}

// NewRegistry registers ps; a duplicate ID panics.
func NewRegistry(ps ...Provider) *Registry {
	r := &Registry{byID: make(map[string]Provider, len(ps))}
	for _, p := range ps {
		if _, dup := r.byID[p.ID()]; dup {
			panic(fmt.Sprintf("githost: duplicate provider %q", p.ID()))
		}
		r.byID[p.ID()] = p
		r.ids = append(r.ids, p.ID())
	}
	return r
}

// Get returns the provider registered under id.
func (r *Registry) Get(id string) (Provider, bool) {
	if r == nil {
		return nil, false
	}
	p, ok := r.byID[id]
	return p, ok
}

// All lists providers in registration order.
func (r *Registry) All() []Provider {
	if r == nil {
		return nil
	}
	out := make([]Provider, 0, len(r.ids))
	for _, id := range r.ids {
		out = append(out, r.byID[id])
	}
	return out
}

// Labels joins the providers' labels with " or ".
func (r *Registry) Labels() string {
	all := r.All()
	labels := make([]string, 0, len(all))
	for _, p := range all {
		labels = append(labels, p.Terms().Label)
	}
	return strings.Join(labels, " or ")
}

// ChangeRequestLabels joins per-provider noun labels with " or ".
func (r *Registry) ChangeRequestLabels() string {
	all := r.All()
	labels := make([]string, 0, len(all))
	for _, p := range all {
		t := p.Terms()
		labels = append(labels, t.Label+" "+t.ChangeRequestNoun)
	}
	return strings.Join(labels, " or ")
}

// LinkLabels joins per-provider issue-link labels with " or ".
func (r *Registry) LinkLabels() string {
	all := r.All()
	labels := make([]string, 0, len(all))
	for _, p := range all {
		t := p.Terms()
		labels = append(labels, t.Label+" "+t.ChangeRequestShort+" or issue link")
	}
	return strings.Join(labels, " or ")
}

// Infos describes every provider.
func (r *Registry) Infos() []Info {
	all := r.All()
	out := make([]Info, 0, len(all))
	for _, p := range all {
		out = append(out, Describe(p))
	}
	return out
}

// ParseLink asks each provider in order.
func (r *Registry) ParseLink(raw string) (Link, bool) {
	raw = r.NormalizeLink(raw)
	for _, p := range r.All() {
		if l, ok := p.ParseLink(raw); ok {
			return l, true
		}
	}
	return Link{}, false
}

// ParseBranchLink asks each branch-link provider in order.
func (r *Registry) ParseBranchLink(ctx context.Context, raw string) (Provider, BranchLinks, BranchLink, bool) {
	raw = r.NormalizeLink(raw)
	for _, p := range r.All() {
		bl, ok := p.(BranchLinks)
		if !ok {
			continue
		}
		if l, parsed := bl.ParseBranchLink(ctx, raw); parsed {
			return p, bl, l, true
		}
	}
	return nil, nil, BranchLink{}, false
}

// BranchLinkLabels joins per-provider branch-link labels with " or ".
func (r *Registry) BranchLinkLabels() string {
	var labels []string
	for _, p := range r.All() {
		if _, ok := p.(BranchLinks); !ok {
			continue
		}
		t := p.Terms()
		labels = append(labels, t.Label+" "+t.ChangeRequestShort+" or branch link")
	}
	return strings.Join(labels, " or ")
}

// ParseChangeRequestLink asks each change-request provider in order.
func (r *Registry) ParseChangeRequestLink(ctx context.Context, raw string) (Provider, Repo, int, bool) {
	raw = r.NormalizeLink(raw)
	for _, p := range r.All() {
		cl, ok := p.(ChangeRequestLinks)
		if !ok {
			continue
		}
		if repo, n, parsed := cl.ParseChangeRequestLink(ctx, raw); parsed {
			return p, repo, n, true
		}
	}
	return nil, Repo{}, 0, false
}

// LinkDetail resolves a pasted issue or change request link to its title and canonical URL; false
// when the link is not one, the provider cannot read details, or the host call failed.
func (r *Registry) LinkDetail(ctx context.Context, raw string) (LinkDetail, bool) {
	p, _, l, ok := r.ParseBranchLink(ctx, raw)
	if !ok || l.Number <= 0 {
		return LinkDetail{}, false
	}
	ld, ok := p.(LinkDetails)
	if !ok {
		return LinkDetail{}, false
	}
	d, s := ld.LinkDetail(ctx, l.Repo, l.Number)
	if !s.OK() {
		return LinkDetail{}, false
	}
	return d, true
}

// IsChangeRequestURL is true when any provider accepts u.
func (r *Registry) IsChangeRequestURL(ctx context.Context, u *url.URL) bool {
	for _, p := range r.All() {
		if p.IsChangeRequestURL(ctx, u) {
			return true
		}
	}
	return false
}

// Selector picks the host for one repository.
type Selector struct{ Registry *Registry }

// Resolve picks the host for one repository; off yields none.
func (s Selector) Resolve(ctx context.Context, setting, remoteURL string) (Provider, Repo, bool) {
	if s.Registry == nil || setting == SettingOff {
		return nil, Repo{}, false
	}
	if setting != "" && setting != SettingAuto {
		if p, ok := s.Registry.Get(setting); ok {
			repo, parsed := p.ParseRemote(remoteURL)
			return p, repo, parsed
		}
		slog.Warn("githost: unknown provider, detecting from remote", "scope", "githost", "provider", setting)
	}
	for _, p := range s.Registry.All() {
		if repo, ok := p.ParseRemote(remoteURL); ok && p.Claims(ctx, repo.Host) {
			return p, repo, true
		}
	}
	return nil, Repo{}, false
}
