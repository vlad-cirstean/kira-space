//go:build !linux && !darwin

package daemon

import (
	"errors"
	"net"
)

// peerUID has no implementation here, so every connection is refused: fail closed.
func peerUID(*net.UnixConn) (int, error) {
	return 0, errors.New("peer credentials unsupported on this platform")
}
