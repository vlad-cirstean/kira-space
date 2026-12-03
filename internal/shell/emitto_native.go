//go:build !server

package shell

import "github.com/wailsapp/wails/v3/pkg/application"

// A key naming no live window (already closed, or never existed) is a silent no-op, matching Emit's
// own "no app yet" no-op above.
func (e *emitter) EmitTo(windowKey string, name string, data any) {
	app := e.app.Load()
	if app == nil {
		return
	}
	win, ok := app.Window.GetByName(windowKey)
	if !ok {
		return
	}
	win.DispatchWailsEvent(&application.CustomEvent{Name: name, Data: data})
}
