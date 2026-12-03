package shell

import (
	"github.com/wailsapp/wails/v3/pkg/application"
	"github.com/wailsapp/wails/v3/pkg/events"
)

// AttachSystemWake fires onWake after the machine comes back from sleep. Wails observes NSWorkspaceDidWakeNotification
// (application_darwin.go) and posts events.Mac.ApplicationDidWake from its app delegate, so there is no pmset poll and no
// IOKit cgo of our own.
//
// Registering this listener is load-bearing, not only how we hear about the event: the delegate body is
// `if (hasListeners(EventApplicationDidWake)) processApplicationEvent(...)` (application_darwin_delegate.m), so an unobserved
// event is never posted.
//
// events.Mac.ApplicationDidWake, not events.Common.SystemDidWake: the delegate posts the mac id, and AttachReopen (repo-root
// internal/shell) uses the events.Mac.* vocabulary. On Linux (wails3 task dev, and the -tags server build) the event never
// fires; the keep-awake driver is a no-op there.
func AttachSystemWake(app *application.App, onWake func()) (detach func()) {
	return app.Event.OnApplicationEvent(events.Mac.ApplicationDidWake, func(*application.ApplicationEvent) {
		onWake()
	})
}
