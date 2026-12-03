package bridge

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
)

// StreamName is the one named stream.
const StreamName = "engine"

// ServeEngineStream runs for one connection and returns when the renderer closes. HandleDataFrameAsync runs
// each frame on its own goroutine, bounded per session; responses are correlated by id, so out-of-order
// completion is the renderer's contract (port.ts pending map).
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
