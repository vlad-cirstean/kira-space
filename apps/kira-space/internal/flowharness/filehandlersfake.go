package flowharness

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/filehandlers"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/fakehandlers"
	wire "github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/filehandlers"
)

// FakeHandlers is fakehandlers.Handlers behind the app's own registry interface.
type FakeHandlers struct{ *fakehandlers.Handlers }

var _ filehandlers.Registry = (*FakeHandlers)(nil)

// NewFakeHandlers returns a database whose only installed app is Kira Space.
func NewFakeHandlers() *FakeHandlers { return &FakeHandlers{fakehandlers.New()} }

// Declare makes ext resolve to a real type, handled by app (zero App means no handler).
func (f *FakeHandlers) Declare(ext string, app filehandlers.App) {
	f.Handlers.Declare(ext, wire.App(app))
}

// Install makes app a valid target for SetDefault.
func (f *FakeHandlers) Install(app filehandlers.App) { f.Handlers.Install(wire.App(app)) }

// Uninstall removes app, as dragging it to the Trash does.
func (f *FakeHandlers) Uninstall(app filehandlers.App) { f.Handlers.Uninstall(wire.App(app)) }

// HandlerOf returns the current handler of ext.
func (f *FakeHandlers) HandlerOf(ext string) filehandlers.App {
	return filehandlers.App(f.Handlers.HandlerOf(ext))
}

func (f *FakeHandlers) Supported() bool { return true }

func (f *FakeHandlers) Default(uti string) (filehandlers.App, error) {
	app, err := f.Handlers.Default(uti)
	return filehandlers.App(app), err
}

func (f *FakeHandlers) Self() filehandlers.App { return filehandlers.App(f.Handlers.Self()) }
