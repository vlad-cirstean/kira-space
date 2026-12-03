package github

import (
	"context"
	"encoding/json"
	"errors"
	"time"
)

// apiVersionHeader pins every `gh api` call to one REST API version, so a GitHub default bump cannot change field shapes.
const apiVersionHeader = "2022-11-28"

// Client is the whole GitHub-facing surface; new GitHub features add methods here, not a second client.
type Client struct {
	discovery *Discovery
	runner    Runner
}

// NewClient constructs a Client over discovery/runner.
func NewClient(discovery *Discovery, runner Runner) *Client {
	return &Client{discovery: discovery, runner: runner}
}

// Hosts is Discovery.Hosts: github.com plus every host probed successfully.
func (c *Client) Hosts(ctx context.Context) []string {
	return c.discovery.Hosts(ctx)
}

// Account is the `gh` login Discovery parsed for host ("" when unauthenticated or unknown).
func (c *Client) Account(ctx context.Context, host string) string {
	return c.discovery.Status(ctx, host).Account
}

// commonArgv builds the `gh api` prefix (host, GET, Accept and API-version headers) shared by every call.
func commonArgv(host, path string) []string {
	return methodArgv(host, "GET", path)
}

func methodArgv(host, method, path string) []string {
	return []string{
		"api", "--hostname", host, "--method", method,
		"-H", "Accept: application/vnd.github+json",
		"-H", "X-GitHub-Api-Version: " + apiVersionHeader,
		path,
	}
}

// get resolves host Status (no spawn unless "ok"), runs `gh api`, classifies, and decodes into out only on "ok".
// ctx is checked before classify, as gitclient.Classify does.
func (c *Client) get(ctx context.Context, repo Repo, path string, out any) Status {
	return c.call(ctx, repo, commonArgv(repo.Host, path), out)
}

// call runs one `gh api` argv under the same auth gate, timeout and classification as get.
func (c *Client) call(ctx context.Context, repo Repo, args []string, out any) Status {
	return c.callWithin(ctx, repo, args, out, apiTimeout, false)
}

// callWithin is call with an explicit timeout. A write that times out may still have landed, so
// its reason says so instead of reading as "not sent" and inviting a duplicate.
func (c *Client) callWithin(ctx context.Context, repo Repo, args []string, out any, timeout time.Duration, write bool) Status {
	authStatus := c.discovery.Status(ctx, repo.Host)
	if !authStatus.OK() {
		return authStatus
	}

	res, runErr := c.runner.Run(ctx, authStatus.Path, Spec{Args: args, Timeout: timeout})
	status := classify(repo.Host, res, runErr, ctx.Err())
	if write && ctx.Err() == nil && errors.Is(runErr, context.DeadlineExceeded) {
		status.Reason = writeTimeoutReason
	}
	if !status.OK() {
		return status
	}

	if out != nil {
		if err := json.Unmarshal(res.Stdout, out); err != nil {
			return Status{Kind: KindForbidden, Host: repo.Host, Reason: reasonUnreadable}
		}
	}
	return status
}
