//go:build kiratest

// Package testbackend applies the options document of a test build: it changes the app's seams
// before appwire.Build, finishes the wiring after it and serves the test calls as service Test.
package testbackend

import (
	"strconv"
	"sync"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/ade"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/agentnotify"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/dbmcp"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost/azure"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/githost/github"
	githostproviders "github.com/kirathecat/kira-studio/apps/kira-space/internal/githost/providers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitsession"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam/standin"
	"github.com/kirathecat/kira-studio/internal/agentsandbox/sandboxtest"
	"github.com/kirathecat/kira-studio/internal/appupdate"
	"github.com/kirathecat/kira-studio/internal/docker"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeclock"
	"github.com/kirathecat/kira-studio/internal/flowtest/fakeprovider"
	"github.com/kirathecat/kira-studio/internal/harness"
	"github.com/kirathecat/kira-studio/internal/harness/claude"
	"github.com/kirathecat/kira-studio/internal/harness/opencode"
	"github.com/kirathecat/kira-studio/internal/harness/providers"
	"github.com/kirathecat/kira-studio/internal/loginshell"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostadapter"
)

// Backend is one test build's seams. Without a document it changes nothing and every test call
// that needs an option is refused.
type Backend struct {
	doc  *testopts.Document
	host hostadapter.Caller

	// The clocks; nil ones cannot be moved.
	scheduler          *fakeclock.Clock
	tasks, phone, azAt *offsetClock

	sandbox *sandboxtest.Fake
	agent   *fakeprovider.Provider
	standIn *standin.Host

	wired *appwire.Wired
	// execScale and execPath are the test's exec time cap scale and search path.
	execScale atomic.Pointer[float64]
	execPath  atomic.Pointer[string]

	mu     sync.Mutex
	holds  map[string]func()
	nextID int
	repos  map[string]*followed
	// down is set once releaseAll ran: nothing is kept past it.
	down bool
	// writeHold is the armed config sync write hold; reached maps hold ids to the held path.
	writeHold *writeHold
	reached   map[string]chan string
}

// New builds the seams of doc, which may be nil; host answers the host calls.
func New(doc *testopts.Document, host hostadapter.Caller) *Backend {
	return &Backend{doc: doc, host: host, holds: map[string]func(){}, repos: map[string]*followed{}, reached: map[string]chan string{}}
}

// Options applies the document to what appwire.Build takes.
func (b *Backend) Options(o *appwire.Options) error {
	d := b.doc
	if d == nil {
		return nil
	}
	if d.UserEnv != "" {
		o.UserEnv = loginshell.NewUserEnv(loginshell.UserEnvOptions{Probe: d.UserEnv == testopts.UserEnvLogin})
	}
	if d.Phone.Network == testopts.Loopback {
		standin.UseLoopback(o)
	}
	if d.Phone.Assets == testopts.Stub {
		o.MobileAssets = standin.PhoneAssets()
	}
	// A test backend finds CLIs on its PATH only, unless the document names system paths.
	claude.SetSystemPaths(d.Agents.ClaudeSystemPaths...)
	opencode.SetSystemPaths()
	o.ConfigSyncWrite = b.configSyncWrite
	b.clocks(o)
	b.limits(o)
	o.DbMcpPort = d.DbMcp.Port
	if o.DbMcpPort == 0 {
		o.DbMcpPort = dbmcp.EphemeralPort
	}
	if d.Sandbox.Mode == testopts.SandboxFake {
		b.sandbox = &sandboxtest.Fake{Dir: d.Sandbox.Dir, NotEnforced: !d.Sandbox.Enforced}
		o.Sandbox = b.sandbox
	}
	b.codeHosts(o)
	b.changeRequests(o)
	b.docker(o)
	b.agents(o)
	if err := b.runner(o); err != nil {
		return err
	}
	if u := d.Update; u != (testopts.Update{}) {
		o.UpdateChecker = appupdate.NewCheckerFrom(appupdate.CheckerOptions{
			AppName: appupdate.Space.Name, Version: u.Running, IndexURL: u.Server, Asset: u.Asset,
		})
	}
	b.hostSeams(o)
	return nil
}

func (b *Backend) clocks(o *appwire.Options) {
	c := b.doc.Clocks
	if c.SchedulerStart != nil {
		b.scheduler = fakeclock.New(*c.SchedulerStart)
		o.Clock = b.scheduler
	}
	b.tasks, b.phone = newOffsetClock(c.TasksStart), newOffsetClock(c.PhoneStart)
	o.TaskNow, o.MobileNow = b.tasks.Now, b.phone.Now
}

// duration is a document value the app reads 0 of as its own default: a written 0 is 1 ns, no
// wait. nil stays 0.
func duration(ms *int64) time.Duration {
	switch {
	case ms == nil:
		return 0
	case *ms == 0:
		return time.Nanosecond
	}
	return time.Duration(*ms) * time.Millisecond
}

func (b *Backend) limits(o *appwire.Options) {
	l := b.doc.Limits
	o.TrackerGrace = duration(l.TrackerGraceMs)
	o.SessionRestoreWindow = duration(l.SessionRestoreWindowMs)
	o.TaskRequestWait = duration(l.TaskRequestWaitMs)
	o.SmartTimeout = duration(l.SmartTimeoutMs)
	o.ScheduleTimeout = duration(l.ScheduleTimeoutMs)
	if v := l.NotifyCooldownMs; v != nil {
		agentnotify.Cooldown = duration(v)
	}
	if v := l.McpListTTLMs; v != nil {
		ttl := time.Duration(*v) * time.Millisecond
		claude.SetMCPListTTL(ttl)
		opencode.SetMCPListTTL(ttl)
	}
}

type noCLI string

func (n noCLI) Locate(string) (string, []string, bool) {
	return "", []string{string(n) + " (on PATH)"}, false
}

// codeHosts replaces the providers only when the document asks for something of its own.
func (b *Backend) codeHosts(o *appwire.Options) {
	h := b.doc.CodeHosts
	if h.GitHub != testopts.Absent && h.Azure == "" && len(h.Extra) == 0 {
		return
	}
	var gh github.Options
	if h.GitHub == testopts.Absent {
		gh.Locator = noCLI("gh")
	}
	var az azure.Options
	switch h.Azure {
	case testopts.Absent:
		az.Locator = noCLI("az")
	case testopts.Host:
		b.azAt = newOffsetClock(nil)
		az = azure.Options{Locator: azSeam{b.host}, Runner: azSeam{b.host}, Clock: b.azAt}
	}
	extra := []githost.Provider{azure.New(az)}
	for _, id := range h.Extra {
		extra = append(extra, newCodeHost(b.host, id))
	}
	o.GitHosts = githostproviders.New(gh, extra...)
}

// changeRequests is manual and unwatched unless the document turns it on.
func (b *Backend) changeRequests(o *appwire.Options) {
	s := b.doc.ChangeRequests.Sync
	sync := gitsession.CRSyncConfig{
		Disabled: !s.Enabled, StartDelay: duration(s.StartDelayMs), MinGap: duration(s.MinGapMs),
		FocusedInterval: duration(s.FocusedIntervalMs), BlurredInterval: duration(s.BlurredIntervalMs),
		ChecksInterval: duration(s.ChecksIntervalMs), SweepInterval: duration(s.SweepIntervalMs),
		ContinueDelay: duration(s.ContinueDelayMs), BackoffInitial: duration(s.BackoffInitialMs),
		BackoffMax: duration(s.BackoffMaxMs),
	}
	if s.PageCap != nil {
		sync.PageCap = *s.PageCap
	}
	o.ChangeRequestSync = sync
	o.CRWatch = ade.CRWatchConfig{Disabled: !b.doc.ChangeRequests.Watch}
}

func (b *Backend) docker(o *appwire.Options) {
	d := b.doc.Docker
	if r := d.Restore; r != nil {
		o.DockerExtra = append(o.DockerExtra, docker.WithRestoreTiming(duration(&r.TickMs), duration(&r.GraceMs), duration(&r.PolicyWaitMs)))
	}
	if d.BootProbe == testopts.Host {
		o.DockerExtra = append(o.DockerExtra, docker.WithBootProbe(bootProbe(b.host)))
	}
}

func (b *Backend) agents(o *appwire.Options) {
	var extra []harness.Provider
	for _, id := range b.doc.Agents.Providers {
		if id == testopts.ProviderLean {
			extra = append(extra, fakeprovider.NewLean())
			continue
		}
		b.agent = fakeprovider.New()
		extra = append(extra, b.agent)
	}
	if len(extra) > 0 {
		o.Providers = providers.New(extra...)
	}
}

func (b *Backend) runner(o *appwire.Options) error {
	r := b.doc.Runner
	if r.Source == "" {
		return nil
	}
	o.Runner = &appwire.RunnerOptions{Source: r.Source, Home: r.Home, Version: r.Version}
	if s := r.StandIn; s != nil {
		host, err := standin.NewHost(r.Source, s.State, s.Work)
		if err != nil {
			return err
		}
		b.standIn = host
		o.Runner.HostBackend, o.Runner.HostWorkRoot, o.Runner.HostRunner = host, host.Work(), host.Runner()
	}
	return nil
}

// Wire finishes what Options could not: it runs after appwire.Build and before anything serves.
func (b *Backend) Wire(w *appwire.Wired) {
	b.wired = w
	// A held git write blocks the teardown, so every grant and hold ends first.
	w.OnTeardown(b.releaseAll)
	b.wireExec(w)
	if b.doc == nil {
		return
	}
	m := b.doc.DbMcp
	w.DbMcp.Limits = append(w.DbMcp.Limits, extraLimits(m.ExtraLimits)...)
	if m.HeldPerResultBytes != nil && m.HeldTotalBytes != nil {
		w.DbMcp.Approvals.SetHeldCaps(*m.HeldPerResultBytes, *m.HeldTotalBytes)
	}
	if m.ApprovalTimeoutMs != nil {
		w.DbMcp.Approvals.SetTimeout(duration(m.ApprovalTimeoutMs))
	}
}

// Shell adjusts what the window manager is bound with.
func (b *Backend) Shell(h *appwire.ShellHooks) {
	if b.doc == nil {
		return
	}
	wayland := b.doc.Wayland
	h.Wayland = func() bool { return wayland }
}

// hold registers release under a new id.
func (b *Backend) hold(release func()) string {
	b.mu.Lock()
	defer b.mu.Unlock()
	b.nextID++
	id := "hold-" + strconv.Itoa(b.nextID)
	b.holds[id] = release
	return id
}

// release ends the grant or hold id; an unknown one is already released.
func (b *Backend) release(id string) {
	b.mu.Lock()
	release := b.holds[id]
	delete(b.holds, id)
	b.mu.Unlock()
	if release != nil {
		release()
	}
}

func (b *Backend) releaseAll() {
	b.mu.Lock()
	holds, repos := b.holds, b.repos
	b.holds, b.repos = map[string]func(){}, map[string]*followed{}
	b.down = true
	b.mu.Unlock()
	for _, release := range holds {
		release()
	}
	for _, f := range repos {
		f.release()
	}
}
