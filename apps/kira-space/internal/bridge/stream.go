package bridge

// StreamSession is what ServeGitGraph needs from a renderer connection, copied because
// ServeEngineStream pulls in internal/adapterhost; *application.StreamConn satisfies it.
type StreamSession interface {
	Send(frame []byte) error
	Receive() ([]byte, error)
}
