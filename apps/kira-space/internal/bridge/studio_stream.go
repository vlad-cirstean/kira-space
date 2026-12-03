package bridge

import (
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/adapterhost"
)

// StreamName is the one named stream.
const StreamName = "engine"

// ServeEngineStream runs for one connection until the renderer closes; frames run on bounded
// goroutines, so out-of-order completion is the renderer's contract.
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
