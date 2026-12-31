// Package fakehandlers is an in-memory default-app database for flow tests. It lives in the test
// process; a test backend asks it over the test.fileHandlers host calls.
package fakehandlers

import (
	"fmt"
	"sync"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/filehandlers"
)

// Registry is what answers the default-app calls.
type Registry interface {
	Resolve(ext string) (uti string, dynamic bool)
	Default(uti string) (filehandlers.App, error)
	SetDefault(uti, appPath string) error
	Self() filehandlers.App
}

var _ Registry = (*Handlers)(nil)

// Handlers is an in-memory default-app database; extensions are unavailable unless Declare'd.
type Handlers struct {
	mu        sync.Mutex
	declared  map[string]bool
	shared    map[string]string // ext -> ext whose type it shares
	defaults  map[string]filehandlers.App
	installed map[string]filehandlers.App
	self      filehandlers.App
}

// New returns a database whose only installed app is Kira Space.
func New() *Handlers {
	self := filehandlers.App{Path: "/Applications/Kira Space.app", BundleID: "com.kirathecat.kira-space", Name: "Kira Space"}
	return &Handlers{
		declared: map[string]bool{}, shared: map[string]string{}, defaults: map[string]filehandlers.App{},
		installed: map[string]filehandlers.App{self.Path: self}, self: self,
	}
}

func (f *Handlers) uti(ext string) string {
	if with, ok := f.shared[ext]; ok {
		ext = with
	}
	return "test.uti." + ext
}

// Share makes ext resolve to the same type as with (yml and yaml); both must be Declare'd.
func (f *Handlers) Share(ext, with string) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.shared[ext] = with
}

// Declare makes ext resolve to a real type, handled by app (zero App means no handler).
func (f *Handlers) Declare(ext string, app filehandlers.App) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.declared[ext] = true
	if app.Path != "" {
		f.defaults[f.uti(ext)] = app
	}
}

// Install makes app a valid target for SetDefault.
func (f *Handlers) Install(app filehandlers.App) {
	f.mu.Lock()
	defer f.mu.Unlock()
	f.installed[app.Path] = app
}

// Uninstall removes app, as dragging it to the Trash does.
func (f *Handlers) Uninstall(app filehandlers.App) {
	f.mu.Lock()
	defer f.mu.Unlock()
	delete(f.installed, app.Path)
}

// HandlerOf returns the current handler of ext.
func (f *Handlers) HandlerOf(ext string) filehandlers.App {
	f.mu.Lock()
	defer f.mu.Unlock()
	return f.defaults[f.uti(ext)]
}

func (f *Handlers) Resolve(ext string) (string, bool) {
	f.mu.Lock()
	defer f.mu.Unlock()
	return f.uti(ext), !f.declared[ext]
}

func (f *Handlers) Default(uti string) (filehandlers.App, error) {
	f.mu.Lock()
	defer f.mu.Unlock()
	return f.defaults[uti], nil
}

func (f *Handlers) SetDefault(uti, appPath string) error {
	f.mu.Lock()
	defer f.mu.Unlock()
	app, ok := f.installed[appPath]
	if !ok {
		return fmt.Errorf("app not found: %s", appPath)
	}
	f.defaults[uti] = app
	return nil
}

func (f *Handlers) Self() filehandlers.App { return f.self }
