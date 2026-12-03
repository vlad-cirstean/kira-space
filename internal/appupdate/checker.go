// Package appupdate checks for and installs releases, dependency-free (no githost/github,
// httpclient or Wails) so an httptest server drives it. githost/github needs an authenticated `gh`,
// and httpclient is the user-facing request builder.
package appupdate

import (
	"context"
	"errors"
	"fmt"
	"log/slog"
	"net"
	"net/http"
	"regexp"
	"strings"
	"sync"
	"time"

	"golang.org/x/sync/singleflight"

	"github.com/kirathecat/kira-studio/internal/releaseline"
)

const (
	repoOwner = "vlad-cirstean"
	repoName  = "kira-space"

	RepoURL = "https://github.com/" + repoOwner + "/" + repoName

	// indexURL is metadata, never a binary: the latest release's index asset (a web redirect, no
	// API rate limit); S10 in scripts/verify-packaging.sh allows exactly this URL.
	indexURL = RepoURL + "/releases/latest/download/" + releaseIndexAsset

	requestTimeout = 10 * time.Second // githost/github's own apiTimeout, same reasoning
)

// okInterval and failureInterval mirror cliprobe/cache.go's OKTTL split: hold a good answer long,
// retry a failure sooner.
const (
	okInterval      = 6 * time.Hour
	failureInterval = 30 * time.Minute
)

// Result is Status's answer; versions carry no v prefix, TargetVersion is the offered step,
// NewestVersion the highest published.
type Result struct {
	UpdateAvailable bool
	CurrentVersion  string
	TargetVersion   string
	NewestVersion   string
}

// Checker owns one cached answer per app process. Safe for concurrent use.
type Checker struct {
	running   string
	userAgent string
	asset     string
	fetch     func(ctx context.Context, userAgent string) ([]releaseline.Release, error) // seam; the real one reads the index over HTTP
	now       func() time.Time

	group singleflight.Group

	mu        sync.Mutex
	checkedAt time.Time
	lastOK    bool
	result    Result
}

// CheckerOptions overrides production wiring; a zero field takes the production value.
type CheckerOptions struct {
	AppName, Version string
	IndexURL         string
	Asset            string
}

// NewChecker builds a Checker over the real fetch; runningVersion is passed in because a repo-root
// package cannot import an app's internal/buildinfo.
func NewChecker(appName, runningVersion string) *Checker {
	return NewCheckerFrom(CheckerOptions{AppName: appName, Version: runningVersion})
}

func NewCheckerFrom(o CheckerOptions) *Checker {
	if o.IndexURL == "" {
		o.IndexURL = indexURL
	}
	if o.Asset == "" {
		o.Asset = platformAsset()
	}
	return &Checker{
		running:   o.Version,
		userAgent: o.AppName + "/" + o.Version,
		asset:     o.Asset,
		fetch: func(ctx context.Context, userAgent string) ([]releaseline.Release, error) {
			return fetchIndex(ctx, o.IndexURL, userAgent)
		},
		now: time.Now,
	}
}

// Status returns the cached answer, refreshing when due; it never errors, a failed check is a debug
// log.
func (c *Checker) Status(ctx context.Context) Result {
	if !isReleaseBuild(c.running) {
		return Result{CurrentVersion: c.running}
	}

	if !c.dueForCheck() {
		c.mu.Lock()
		defer c.mu.Unlock()
		return c.result
	}

	res, _ := c.fetchLatest(ctx)
	return res
}

// ErrNotReleaseBuild: a dev build never checks.
var ErrNotReleaseBuild = errors.New("appupdate: not a release build")

// Check fetches now, whatever the cache holds, returning the error Status hides; it shares Status's
// single-flight.
func (c *Checker) Check(ctx context.Context) (Result, error) {
	if !isReleaseBuild(c.running) {
		return Result{CurrentVersion: c.running}, ErrNotReleaseBuild
	}
	return c.fetchLatest(ctx)
}

var statusErrRe = regexp.MustCompile(`unexpected status (\d+)$`)

// errRateLimited: GitHub answered 429, or 403 with an empty rate-limit budget.
var errRateLimited = errors.New("appupdate: rate limited")

// FailureCause maps a failed check to a short, URL-free reason for the user.
func FailureCause(err error) string {
	var netErr net.Error
	switch {
	case errors.Is(err, errRateLimited):
		return "rate limited"
	case errors.Is(err, context.DeadlineExceeded) || (errors.As(err, &netErr) && netErr.Timeout()):
		return "timed out"
	case errors.As(err, new(*net.OpError)) || errors.As(err, new(*net.DNSError)):
		return "offline"
	}
	if m := statusErrRe.FindStringSubmatch(err.Error()); m != nil {
		return "unexpected status " + m[1]
	}
	return "unknown error"
}

type fetched struct {
	result Result
	err    error
}

func (c *Checker) fetchLatest(ctx context.Context) (Result, error) {
	v, _, _ := c.group.Do("latest", func() (any, error) {
		res, err := c.refresh(ctx)
		return fetched{res, err}, nil
	})
	f := v.(fetched)
	return f.result, f.err
}

// dueForCheck: okInterval after a success, failureInterval after a failure.
func (c *Checker) dueForCheck() bool {
	c.mu.Lock()
	defer c.mu.Unlock()
	if c.checkedAt.IsZero() {
		return true
	}
	interval := failureInterval
	if c.lastOK {
		interval = okInterval
	}
	return c.now().Sub(c.checkedAt) >= interval
}

// refresh performs the real fetch and updates the cache.
func (c *Checker) refresh(ctx context.Context) (Result, error) {
	rels, err := c.fetch(ctx, c.userAgent)

	c.mu.Lock()
	defer c.mu.Unlock()
	c.checkedAt = c.now()
	if err != nil {
		c.lastOK = false
		slog.Debug("appupdate: check failed", "scope", "appupdate", "err", err)
		return c.result, err
	}
	c.lastOK = true
	c.result = buildResult(c.running, c.asset, rels)
	return c.result, nil
}

// buildResult turns the release index into this package's Result via the stepping rule.
func buildResult(running, asset string, rels []releaseline.Release) Result {
	step := releaseline.NextStep(running, rels, asset)
	return Result{
		UpdateAvailable: step.Target != "",
		CurrentVersion:  strings.TrimPrefix(running, "v"),
		TargetVersion:   step.Target,
		NewestVersion:   step.Newest,
	}
}

// TLS config left nil, so verification is on with no opt-out.
var httpClient = &http.Client{
	Transport: &http.Transport{
		Proxy: http.ProxyFromEnvironment,
	},
}

// fetchIndex is one GET of the release index; only the decoded subset of releaseline.Release is
// read, never a download URL.
func fetchIndex(ctx context.Context, url, userAgent string) ([]releaseline.Release, error) {
	ctx, cancel := context.WithTimeout(ctx, requestTimeout)
	defer cancel()

	req, err := http.NewRequestWithContext(ctx, http.MethodGet, url, nil)
	if err != nil {
		return nil, err
	}
	req.Header.Set("User-Agent", userAgent)

	resp, err := httpClient.Do(req)
	if err != nil {
		return nil, err
	}
	defer resp.Body.Close()

	if resp.StatusCode == http.StatusTooManyRequests ||
		(resp.StatusCode == http.StatusForbidden && resp.Header.Get("X-RateLimit-Remaining") == "0") {
		return nil, errRateLimited
	}
	if resp.StatusCode != http.StatusOK {
		return nil, fmt.Errorf("appupdate: unexpected status %d", resp.StatusCode)
	}
	return releaseline.ParseIndex(resp.Body)
}
