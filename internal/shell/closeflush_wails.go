package shell

import (
	"github.com/wailsapp/wails/v3/pkg/application"
	wailsevents "github.com/wailsapp/wails/v3/pkg/events"
)

// AttachCloseFlush registers the WindowClosing hook that holds a closing window, asks it to flush
// pending tab-state, and closes on the ack or closeFlushTimeout. Close() itself emits
// WindowClosing, so an always-cancel hook calling it loops forever; the gate makes it one-shot.
//
// Closing the last window calls Hide(), not Close(): Wails v3.1.0 does not guarantee the WKWebView
// helpers exit after Close(), and with GetAll() empty the next Dock reopen (main.go's reopenWindow)
// minted a second window and leaked a process per cycle. Hide() never emits WindowClosing, and
// AttachReopen mints a window only when GetAll() is empty. A non-last window still calls Close().
//
// A user close of a window with unsaved files is cancelled and signalled to the page as
// ChannelWindowCloseHeld unless quitting() or released: the page asks, and a Discard releases and
// closes. The quit gate asks for the drafts on a quit.
//
// Known limitation: when quitting closes windows one by one (macOS termination), the hook holds
// each up to closeFlushTimeout on an ack the renderer may be past sending; AppKit sequencing is
// unobservable here (**[needs a Mac]**). Quitting always calls Close().
func AttachCloseFlush(
	win *application.WebviewWindow,
	key string,
	coordinator *CloseFlushCoordinator,
	isLastWindow func() bool,
	quitting func() bool,
) {
	gate := coordinator.Gate(key)
	win.RegisterHook(wailsevents.Common.WindowClosing, func(event *application.WindowEvent) {
		held, flush := gate.Request(quitting(), isLastWindow)
		if held {
			event.Cancel()
			return
		}
		if flush == nil {
			return
		}
		event.Cancel()
		go func() {
			if flush() {
				// Reused, not destroyed — see this function's own doc comment.
				win.Hide()
				// Safe because Hide() never emits WindowClosing: nothing re-enters this closure
				// before Rearm, so no second real close slips past the gate.
				gate.Rearm()
				return
			}
			// Safe on every path into a close, quit handshake included. **[needs a Mac]**: only a
			// packaged build's Activity Monitor shows whether macOS reaps it.
			win.SetURL("about:blank")
			win.Close()
		}()
	})
}
