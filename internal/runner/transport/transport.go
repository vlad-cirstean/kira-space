// Package transport is the one seam between the runner client and whatever carries its bytes: a
// unix socket today, a container exec or ssh process later. Session, replay and routed-op code
// takes a client.Conn and never sees the transport under it.
package transport

import (
	"context"
	"io"
	"net"
)

// Link is one established byte stream to a runner daemon, before the handshake.
type Link = io.ReadWriteCloser

// Transport opens Links. Dial is called again for every reconnect.
type Transport interface {
	Dial(ctx context.Context) (Link, error)
	Name() string // "local", later "docker:<host>" and "ssh:<host>"
}

// UnixSocket dials a daemon's unix socket.
type UnixSocket struct {
	Path string
}

func (u UnixSocket) Dial(ctx context.Context) (Link, error) {
	var d net.Dialer
	return d.DialContext(ctx, "unix", u.Path)
}

func (UnixSocket) Name() string { return "local" }
