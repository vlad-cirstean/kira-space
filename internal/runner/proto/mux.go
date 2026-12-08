package proto

import (
	"io"
	"time"

	"github.com/xtaci/smux"
)

// MuxConfig is the smux config both sides use after the handshake.
func MuxConfig() *smux.Config {
	return &smux.Config{
		Version:           2,
		KeepAliveInterval: 10 * time.Second,
		KeepAliveTimeout:  30 * time.Second,
		MaxFrameSize:      32 << 10,
		MaxReceiveBuffer:  4 << 20,
		MaxStreamBuffer:   256 << 10,
	}
}

// NewClientSession wraps a handshaken link on the desktop side.
func NewClientSession(link io.ReadWriteCloser) (*smux.Session, error) {
	return smux.Client(link, MuxConfig())
}

// NewServerSession wraps a handshaken link on the runner side. Either side may open streams.
func NewServerSession(link io.ReadWriteCloser) (*smux.Session, error) {
	return smux.Server(link, MuxConfig())
}

// OpenControl opens the control stream: the first stream the client opens.
func OpenControl(s *smux.Session) (*smux.Stream, error) { return s.OpenStream() }

// AcceptControl accepts the control stream: the first stream the runner accepts.
func AcceptControl(s *smux.Session) (*smux.Stream, error) { return s.AcceptStream() }
