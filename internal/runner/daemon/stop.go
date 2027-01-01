package daemon

import (
	"io"
	"time"

	"github.com/xtaci/smux"

	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// stopReplyWait bounds the wait for the client to close the StopAll stream before the daemon exits.
const stopReplyWait = 5 * time.Second

// stopAll ends every running session, answers, and with Exit closes the daemon after the reply.
func (c *clientConn) stopAll(st *smux.Stream, m *proto.StopAll) {
	grace := time.Duration(proto.DefaultStopGraceMs) * time.Millisecond
	if m.GraceMs > 0 {
		grace = time.Duration(min(m.GraceMs, proto.MaxStopGraceMs)) * time.Millisecond
	}
	ids := c.s.mgr.StopAll(grace)
	c.s.log.Info("runner stop all", "count", len(ids), "exit", m.Exit)
	err := proto.WriteFrame(st, &proto.StoppedAll{Req: m.Req, Sessions: ids})
	if !m.Exit {
		return
	}
	// A written reply is not a read one: closing now ends the client's whole link, which discards
	// what its stream still buffers. The client closes the stream once it has the reply.
	if err == nil && st.SetReadDeadline(time.Now().Add(stopReplyWait)) == nil {
		_, _ = io.Copy(io.Discard, st)
	}
	go func() { _ = c.s.Close() }() // Close waits for this stream's handler
}
