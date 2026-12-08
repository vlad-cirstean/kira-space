package daemon

import (
	"time"

	"github.com/xtaci/smux"

	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// stopAll ends every running session, answers, and with Exit closes the daemon after the reply.
func (c *clientConn) stopAll(st *smux.Stream, m *proto.StopAll) {
	grace := time.Duration(proto.DefaultStopGraceMs) * time.Millisecond
	if m.GraceMs > 0 {
		grace = time.Duration(min(m.GraceMs, proto.MaxStopGraceMs)) * time.Millisecond
	}
	ids := c.s.mgr.StopAll(grace)
	c.s.log.Info("runner stop all", "count", len(ids), "exit", m.Exit)
	_ = proto.WriteFrame(st, &proto.StoppedAll{Req: m.Req, Sessions: ids})
	if m.Exit {
		go func() { _ = c.s.Close() }() // Close waits for this stream's handler
	}
}
