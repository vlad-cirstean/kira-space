//go:build kiratest

// Package testdoc reads and checks the options document of a test build, once per process. A
// message names a field and a reason, never a value.
package testdoc

import (
	"errors"
	"fmt"
	"os"
	"path/filepath"
	"slices"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/jsonx"
)

// Env names the document's file. Unset, every option is the product's default.
const Env = "KIRA_TEST_OPTIONS"

// Load is the document of this process, nil when Env is unset.
var Load = sync.OnceValues(func() (*testopts.Document, error) {
	path := os.Getenv(Env)
	if path == "" {
		return nil, nil
	}
	return read(path)
})

func read(path string) (*testopts.Document, error) {
	data, err := readFile(path)
	if err != nil {
		return nil, errors.New("file: cannot be read")
	}
	var doc testopts.Document
	if err := jsonx.Strict(data, &doc); err != nil {
		return nil, errors.New("document: " + jsonx.Reason(err))
	}
	if err := check(&doc); err != nil {
		return nil, err
	}
	return &doc, nil
}

// readFile takes a relative path too: the host Service wants an absolute one.
func readFile(path string) ([]byte, error) {
	abs, err := filepath.Abs(path)
	if err != nil {
		return nil, err
	}
	return fileservice.Host().ReadFile(abs)
}

// checks collects the first failure.
type checks struct{ err error }

func (c *checks) require(ok bool, field, reason string) {
	if c.err == nil && !ok {
		c.err = fmt.Errorf("%s: %s", field, reason)
	}
}

// oneOf accepts "" for the product's default.
func (c *checks) oneOf(field, v string, allowed ...string) {
	c.require(v == "" || slices.Contains(allowed, v), field, "unknown value")
}

func (c *checks) abs(field, v string) {
	c.require(filepath.IsAbs(v), field, "not an absolute path")
}

func (c *checks) notNegative(field string, v *int64) {
	c.require(v == nil || *v >= 0, field, "negative")
}

func check(d *testopts.Document) error {
	c := &checks{}
	c.require(d.Version == testopts.Version, "version", "unsupported")
	c.oneOf("secrets", d.Secrets, testopts.SecretsInsecure, testopts.SecretsUnavailable)
	c.oneOf("userEnv", d.UserEnv, testopts.UserEnvProcess, testopts.UserEnvLogin)
	c.oneOf("phone.network", d.Phone.Network, testopts.Loopback)
	c.oneOf("phone.assets", d.Phone.Assets, testopts.Stub)
	checkLimits(c, d)
	checkDbMcp(c, d.DbMcp)
	checkSeams(c, d)
	checkRunner(c, d.Runner)
	// This program would ignore it, and a test would take that for a kill that did not happen.
	c.require(d.Upgrade.StopAfter == "", "upgrade.stopAfter", "only kira-headless takes it")
	return c.err
}

func checkLimits(c *checks, d *testopts.Document) {
	l, s := d.Limits, d.ChangeRequests.Sync
	for field, v := range map[string]*int64{
		"limits.trackerGraceMs": l.TrackerGraceMs, "limits.sessionRestoreWindowMs": l.SessionRestoreWindowMs,
		"limits.taskRequestWaitMs": l.TaskRequestWaitMs, "limits.smartTimeoutMs": l.SmartTimeoutMs,
		"limits.scheduleTimeoutMs": l.ScheduleTimeoutMs, "limits.notifyCooldownMs": l.NotifyCooldownMs,
		"limits.mcpListTtlMs":              l.McpListTTLMs,
		"changeRequests.sync.startDelayMs": s.StartDelayMs, "changeRequests.sync.minGapMs": s.MinGapMs,
		"changeRequests.sync.focusedIntervalMs": s.FocusedIntervalMs, "changeRequests.sync.blurredIntervalMs": s.BlurredIntervalMs,
		"changeRequests.sync.checksIntervalMs": s.ChecksIntervalMs, "changeRequests.sync.sweepIntervalMs": s.SweepIntervalMs,
		"changeRequests.sync.continueDelayMs": s.ContinueDelayMs, "changeRequests.sync.backoffInitialMs": s.BackoffInitialMs,
		"changeRequests.sync.backoffMaxMs": s.BackoffMaxMs,
	} {
		c.notNegative(field, v)
	}
	c.require(s.PageCap == nil || *s.PageCap >= 0, "changeRequests.sync.pageCap", "negative")
}

func checkDbMcp(c *checks, m testopts.DbMcp) {
	c.require(m.Port >= 0 && m.Port <= 65535, "dbMcp.port", "out of range")
	c.notNegative("dbMcp.approvalTimeoutMs", m.ApprovalTimeoutMs)
	c.require((m.HeldPerResultBytes == nil) == (m.HeldTotalBytes == nil), "dbMcp.heldTotalBytes", "set both caps or neither")
	c.require(m.HeldPerResultBytes == nil || *m.HeldPerResultBytes >= 0, "dbMcp.heldPerResultBytes", "negative")
	c.require(m.HeldTotalBytes == nil || *m.HeldTotalBytes >= 0, "dbMcp.heldTotalBytes", "negative")
	for _, name := range m.ExtraLimits {
		c.require(slices.Contains([]string{"rows", "time", "browse", "big"}, name), "dbMcp.extraLimits", "unknown value")
	}
}

func checkSeams(c *checks, d *testopts.Document) {
	c.oneOf("sandbox.mode", d.Sandbox.Mode, testopts.SandboxFake, testopts.SandboxSystem)
	if d.Sandbox.Mode == testopts.SandboxFake {
		c.abs("sandbox.dir", d.Sandbox.Dir)
	}
	c.oneOf("codeHosts.github", d.CodeHosts.GitHub, testopts.GitHubOnPath, testopts.Absent)
	c.oneOf("codeHosts.azure", d.CodeHosts.Azure, testopts.Absent, testopts.Host)
	seen := map[string]bool{"": true, "github": true, "azure": true}
	for _, id := range d.CodeHosts.Extra {
		c.require(!seen[id], "codeHosts.extra", "empty, taken or repeated id")
		seen[id] = true
	}
	c.oneOf("docker.bootProbe", d.Docker.BootProbe, testopts.Absent, testopts.Host)
	if r := d.Docker.Restore; r != nil {
		c.require(r.TickMs >= 0 && r.GraceMs >= 0 && r.PolicyWaitMs >= 0, "docker.restore", "negative")
	}
	for _, p := range d.Agents.ClaudeSystemPaths {
		c.abs("agents.claudeSystemPaths", p)
	}
	providers := map[string]bool{}
	for _, p := range d.Agents.Providers {
		c.oneOf("agents.providers", p, testopts.ProviderFake, testopts.ProviderLean)
		c.require(p != "" && !providers[p], "agents.providers", "empty or repeated")
		providers[p] = true
	}
	u := d.Update
	c.require(u == (testopts.Update{}) || u.Running != "", "update.running", "required with server or asset")
}

func checkRunner(c *checks, r testopts.Runner) {
	if r.Source == "" {
		c.require(r.Home == "" && r.Version == "" && r.StandIn == nil, "runner.source", "required")
		return
	}
	c.abs("runner.source", r.Source)
	c.abs("runner.home", r.Home)
	c.require(r.Version != "", "runner.version", "required")
	if s := r.StandIn; s != nil {
		c.abs("runner.standIn.state", s.State)
		c.abs("runner.standIn.work", s.Work)
	}
}
