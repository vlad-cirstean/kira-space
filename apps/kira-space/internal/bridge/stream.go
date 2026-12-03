package bridge

// StreamSession is what ServeGitGraph needs from a renderer connection, copied rather than imported because
// the original file's ServeEngineStream pulls in internal/adapterhost. *application.StreamConn satisfies it
// structurally, so no Wails import.
type StreamSession interface {
	Send(frame []byte) error
	Receive() ([]byte, error)
}
