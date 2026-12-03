package azure

import (
	"bufio"
	"context"
	"encoding/json"
	"strings"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/cliprobe"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
)

const (
	versionTimeout  = 15 * time.Second
	defaultsTimeout = 10 * time.Second
	probeTimeout    = 20 * time.Second
	accountTimeout  = 10 * time.Second
)

// Defaults are the organization and project `az devops configure` holds.
type Defaults struct {
	OrgURL, Project string
}

type defaultsResult struct {
	d  Defaults
	st githost.Status
}

// Discovery locates az, checks the azure-devops extension and probes sign-in per cached
// organization URL.
type Discovery struct {
	locator  cliprobe.Locator
	runner   Runner
	orgs     *cliprobe.Cache[githost.Status] // per organization URL
	tool     *cliprobe.Cache[githost.Status] // the binary and extension, apart from any organization
	defaults *cliprobe.Cache[defaultsResult]
}

// NewDiscovery builds a Discovery over the given seams.
func NewDiscovery(locator cliprobe.Locator, runner Runner, clock cliprobe.Clock) *Discovery {
	statusTTL := cliprobe.Asymmetric(githost.Status.OK)
	return &Discovery{
		locator: locator, runner: runner,
		orgs: cliprobe.NewCache(clock, statusTTL),
		tool: cliprobe.NewCache(clock, statusTTL),
		defaults: cliprobe.NewCache(clock, func(r defaultsResult) time.Duration {
			switch {
			case !r.st.OK():
				return 0 // a failed read is never reused
			case r.d.OrgURL != "":
				return cliprobe.OKTTL
			}
			return cliprobe.NotOKTTL
		}),
	}
}

// Status is whether az can act on org; "" means the default organization.
func (d *Discovery) Status(ctx context.Context, org string) githost.Status {
	return d.orgs.Get(ctx, org, func(ctx context.Context) githost.Status { return d.probe(ctx, org) })
}

// Forget drops org's cached probe ("" is the default), so the next Status asks az again.
func (d *Discovery) Forget(org string) { d.orgs.Forget(org) }

// ForgetDefaults drops the cached defaults and probes depending on them.
func (d *Discovery) ForgetDefaults() {
	d.orgs.Forget("")
	if r, ok := d.defaults.Peek(""); ok {
		d.orgs.Forget(r.d.OrgURL)
	}
	d.defaults.Clear()
	d.tool.Clear()
}

func (d *Discovery) probe(ctx context.Context, org string) githost.Status {
	tool := d.az(ctx)
	if !tool.OK() {
		tool.Site = org
		return tool
	}
	if org == "" {
		def, st := d.loadDefaults(ctx, tool.Path)
		if !st.OK() {
			return st
		}
		if def.OrgURL == "" {
			return status("", githost.KindUnauthenticated, reasonDefaults)
		}
		return d.Status(ctx, def.OrgURL)
	}
	_, err := d.run(ctx, tool.Path, probeTimeout, argv([]string{"devops", "project", "list"}, org, "--top", "1"))
	if st := classify(org, err, ctx.Err(), false); !st.OK() {
		st.Path = tool.Path
		return st
	}
	st := status(org, githost.KindOK, "")
	st.Path, st.Version = tool.Path, tool.Version
	st.Account = d.account(ctx, tool.Path)
	return st
}

func (d *Discovery) az(ctx context.Context) githost.Status {
	return d.tool.Get(ctx, "", d.probeAz)
}

func (d *Discovery) probeAz(ctx context.Context) githost.Status {
	path, probed, found := d.locator.Locate("")
	if !found {
		st := status("", githost.KindNotFound, "Azure CLI is unavailable — install `az` to see Azure Repos pull requests")
		st.Probed = probed
		return st
	}
	out, err := d.run(ctx, path, versionTimeout, []string{"version", "--only-show-errors", "-o", "json"})
	if err != nil {
		st := classify("", err, ctx.Err(), false)
		st.Path = path
		if st.Kind == githost.KindForbidden {
			st.Kind = githost.KindNotFound
		}
		return st
	}
	version, hasExt, ok := parseVersion(out)
	if !ok {
		st := status("", githost.KindNotFound, "az did not report a version")
		st.Path = path
		return st
	}
	if !hasExt {
		st := status("", githost.KindNotFound, reasonExtension)
		st.Path, st.Version = path, version
		return st
	}
	st := status("", githost.KindOK, "")
	st.Path, st.Version = path, version
	return st
}

func parseVersion(out []byte) (version string, hasExt, ok bool) {
	var v struct {
		AzureCLI   string            `json:"azure-cli"`
		Extensions map[string]string `json:"extensions"`
	}
	if json.Unmarshal(out, &v) != nil || v.AzureCLI == "" {
		return "", false, false
	}
	ext, hasExt := v.Extensions["azure-devops"]
	if !hasExt {
		return v.AzureCLI, false, true
	}
	return v.AzureCLI + " (azure-devops " + ext + ")", true, true
}

func (d *Discovery) loadDefaults(ctx context.Context, path string) (Defaults, githost.Status) {
	r := d.defaults.Get(ctx, "", func(ctx context.Context) defaultsResult {
		out, err := d.run(ctx, path, defaultsTimeout, []string{"devops", "configure", "--list", "--only-show-errors"})
		if err != nil {
			st := classify("", err, ctx.Err(), false)
			st.Path = path
			return defaultsResult{st: st}
		}
		return defaultsResult{d: parseDefaults(string(out)), st: githost.Status{Kind: githost.KindOK}}
	})
	return r.d, r.st
}

func parseDefaults(out string) Defaults {
	var def Defaults
	inDefaults := false
	sc := bufio.NewScanner(strings.NewReader(out))
	for sc.Scan() {
		line := strings.TrimSpace(sc.Text())
		if strings.HasPrefix(line, "[") {
			inDefaults = line == "[defaults]"
			continue
		}
		key, val, ok := strings.Cut(line, "=")
		if !inDefaults || !ok {
			continue
		}
		switch strings.TrimSpace(key) {
		case "organization":
			if u, ok := normalizeOrgURL(val); ok {
				def.OrgURL = u
			}
		case "project":
			def.Project = strings.TrimSpace(val)
		}
	}
	return def
}

// Defaults is the default organization URL and project; "" when unset.
func (d *Discovery) Defaults(ctx context.Context) (Defaults, githost.Status) {
	tool := d.az(ctx)
	if !tool.OK() {
		return Defaults{}, tool
	}
	return d.loadDefaults(ctx, tool.Path)
}

// account is the az login, best effort: a PAT sign-in has no az account.
func (d *Discovery) account(ctx context.Context, path string) string {
	out, err := d.run(ctx, path, accountTimeout, []string{"account", "show", "--query", "user.name", "-o", "tsv", "--only-show-errors"})
	if err != nil {
		return ""
	}
	return strings.TrimSpace(string(out))
}

// run spawns az under its own deadline; an expired one (not the caller's) reports a timeoutError.
func (d *Discovery) run(ctx context.Context, path string, timeout time.Duration, args []string) ([]byte, error) {
	return runWithin(ctx, d.runner, path, timeout, args)
}

func runWithin(ctx context.Context, r Runner, path string, timeout time.Duration, args []string) ([]byte, error) {
	rctx, cancel := context.WithTimeout(ctx, timeout)
	defer cancel()
	out, err := r.Run(rctx, path, args)
	if ctx.Err() == nil && rctx.Err() != nil {
		return nil, timeoutError{after: timeout}
	}
	return out, err
}
