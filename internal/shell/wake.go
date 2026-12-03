package shell

import (
	"github.com/wailsapp/wails/v3/pkg/application"
	"github.com/wailsapp/wails/v3/pkg/events"
)

// On Linux (wails3 task dev, and the -tags server build) the event never fires; the keep-awake
// driver is a no-op there.
func AttachSystemWake(app *application.App, onWake func()) (detach func()) {
	return app.Event.OnApplicationEvent(events.Mac.ApplicationDidWake, func(*application.ApplicationEvent) {
		onWake()
	})
}
