// Package imageclip puts several images on the clipboard as separate items, which the host's own
// clipboard call cannot; macOS only.
package imageclip

// Clipboard writes image batches. invoke runs a func on the AppKit main thread.
type Clipboard struct {
	invoke func(func())
}

// New returns a Clipboard; kira-backend and tests call directly, the pasteboard needs no run loop.
func New(invoke func(func())) *Clipboard {
	return &Clipboard{invoke: invoke}
}
