package sidecar

// What the Go client of this protocol (internal/sidecar/client) shares with the server.

// Control message types; host calls reuse call, cancel, result and error.
const (
	TypeHello  = tHello
	TypeCall   = tCall
	TypeCancel = tCancel
	TypeResult = tResult
	TypeError  = tError
	TypeOpen   = tOpen
	TypeClose  = tClose
	TypeWindow = tWindow
	TypeQuit   = tQuit
	TypeOs     = tOs
)

// ResultPrefix, the encoded value and `}` make a result.
const ResultPrefix = resultPrefix

// The message shapes of the control, event and host lanes.
type (
	Inbound       = inbound
	HelloMessage  = helloMessage
	CallMessage   = callMessage
	BareMessage   = bareMessage
	StreamMessage = streamMessage
	ErrorMessage  = errorMessage
	EventMessage  = eventMessage
	WindowMessage = windowMessage
	OsMessage     = osMessage
)

// StreamLane is the lane of the named stream; false for an unknown name.
func StreamLane(name string) (Lane, bool) {
	switch name {
	case "engine":
		return LaneEngine, true
	case "gitgraph":
		return LaneGitGraph, true
	}
	return 0, false
}
