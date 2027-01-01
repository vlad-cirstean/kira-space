package bridge

// StreamSession is what ServeGitGraph needs from a renderer connection, copied because
// ServeEngineStream pulls in internal/adapterhost.
type StreamSession interface {
	Send(frame []byte) error
	Receive() ([]byte, error)
}

// StreamName is the data engine's named stream.
const StreamName = "engine"
