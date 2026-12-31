package wireapp

import (
	"fmt"
	"slices"
	"sync"
	"sync/atomic"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehandlers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/localauth"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/testseam"
)

// FakeHandlers is the default-app database WithFileHandlers takes.
type FakeHandlers = fakehandlers.Handlers

// NewFakeHandlers returns a database whose only installed app is Kira Space.
var NewFakeHandlers = fakehandlers.New

// Editor records the code editor launches; SetMissing makes them fail as without VS Code.
type Editor struct {
	mu      sync.Mutex
	opened  [][]string
	missing bool
}

// open reports whether the editor is missing.
func (e *Editor) open(paths []string) bool {
	e.mu.Lock()
	defer e.mu.Unlock()
	if !e.missing {
		e.opened = append(e.opened, slices.Clone(paths))
	}
	return e.missing
}

func (e *Editor) Opened() [][]string {
	e.mu.Lock()
	defer e.mu.Unlock()
	return slices.Clone(e.opened)
}

func (e *Editor) SetMissing(missing bool) {
	e.mu.Lock()
	defer e.mu.Unlock()
	e.missing = missing
}

// McpInstaller records installs, never touching the real claude config.
type McpInstaller struct {
	mu       sync.Mutex
	Installs []McpInstall
	Known    map[string]bool
}

// McpInstall is one install.
type McpInstall struct{ Name, URL, HelperPath string }

func (m *McpInstaller) install(in McpInstall) {
	m.mu.Lock()
	defer m.mu.Unlock()
	m.Installs = append(m.Installs, in)
}

func (m *McpInstaller) InstallCalls() []McpInstall {
	m.mu.Lock()
	defer m.mu.Unlock()
	return slices.Clone(m.Installs)
}

func (m *McpInstaller) registered(name string) bool {
	m.mu.Lock()
	defer m.mu.Unlock()
	return m.Known[name]
}

// OSAuth scripts the OS authentication prompt; unavailable by default, so a reveal needs in-app
// confirmation.
type OSAuth struct {
	mu        sync.Mutex
	available bool
	outcome   localauth.Outcome
	Prompts   []string
}

func (o *OSAuth) Script(available bool, outcome localauth.Outcome) {
	o.mu.Lock()
	defer o.mu.Unlock()
	o.available, o.outcome = available, outcome
}

func (o *OSAuth) evaluate(reason string) localauth.Outcome {
	o.mu.Lock()
	defer o.mu.Unlock()
	o.Prompts = append(o.Prompts, reason)
	return o.outcome
}

func (o *OSAuth) isAvailable() bool {
	o.mu.Lock()
	defer o.mu.Unlock()
	return o.available
}

// BootProbe turns the engine's real boot marker into the one the app sees.
type BootProbe interface {
	Boot(real testseam.DockerBoot) testseam.DockerBoot
}

// BootGen simulates daemon restarts for the restore tracker; Bump gives the probe a new boot id.
type BootGen struct {
	gen atomic.Int64
	at  atomic.Int64
}

func (b *BootGen) Bump() {
	b.at.Store(time.Now().UnixMilli())
	b.gen.Add(1)
}

func (b *BootGen) Boot(real testseam.DockerBoot) testseam.DockerBoot {
	if b.gen.Load() == 0 {
		return real
	}
	return testseam.DockerBoot{ID: fmt.Sprintf("%s#%d", real.ID, b.gen.Load()), AtMs: b.at.Load()}
}
