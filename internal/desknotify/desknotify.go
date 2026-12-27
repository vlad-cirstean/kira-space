// Package desknotify posts OS desktop notifications. The sidecar's host sink
// (internal/sidecar/hostadapter) delivers them through the desktop shell.
package desknotify

// Note is one notification; Data round-trips through the OS so a click can find its target.
type Note struct {
	ID, Title, Body, Thread string
	Data                    map[string]string
}

type Sink interface {
	Send(Note) error
	// Remove withdraws a delivered or pending notification; unknown ids are a no-op.
	Remove(id string) error
}
