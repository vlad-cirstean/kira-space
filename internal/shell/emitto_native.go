//go:build !server

package shell

import "github.com/wailsapp/wails/v3/pkg/application"

// A key naming no live window is a silent no-op, like Emit with no app yet.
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
