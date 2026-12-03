package bridge

// StreamSession is what ServeGitGraph needs from a renderer connection, copied because the original
// ServeEngineStream pulls in internal/adapterhost. *application.StreamConn satisfies it, so no Wails import.
type StreamSession interface {
	Send(frame []byte) error
	Receive() ([]byte, error)
}
