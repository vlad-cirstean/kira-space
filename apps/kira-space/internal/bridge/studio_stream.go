package bridge

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
)

// StreamName is the one named stream.
const StreamName = "engine"

// ServeEngineStream runs for the life of one connection and returns when the renderer's side closes
// (page reload, window close, app shutdown). HandleDataFrameAsync runs the frame on its own
// goroutine so a slow read never serialises behind it, bounded to a fixed number of concurrent ops
// per session; responses are correlated by id, so out-of-order completion is already the renderer's
// own contract (port.ts's pending map).
func ServeEngineStream(router *adapterhost.Router, conn StreamSession) {
	session, detach := router.AttachStream(conn)
	defer detach()
	for {
		frame, err := conn.Receive()
		if err != nil {
			return
		}
		router.HandleDataFrameAsync(session, frame)
	}
}
