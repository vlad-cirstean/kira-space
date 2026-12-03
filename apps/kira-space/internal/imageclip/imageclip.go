// Package imageclip puts several images on the clipboard as separate items: the web Async Clipboard
// API takes one, Wails' is text only; macOS only.
package imageclip

// Clipboard writes image batches. invoke runs a func on the AppKit main thread.
type Clipboard struct {
	invoke func(func())
}

// New returns a Clipboard; production passes application.InvokeSync, tests may call directly.
func New(invoke func(func())) *Clipboard {
	return &Clipboard{invoke: invoke}
}
