package sidecar

import (
	"encoding/json"

	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// Control message types; host calls reuse call, cancel, result and error.
const (
	tHello  = "hello"
	tCall   = "call"
	tCancel = "cancel"
	tResult = "result"
	tError  = "error"
	tOpen   = "open"
	tClose  = "close"
	tWindow = "window"
	tQuit   = "quit"
)

// inbound is every field a peer message may carry except a window report's, which is decoded whole.
type inbound struct {
	T        string          `json:"t"`
	Protocol int             `json:"protocol"`
	Schema   string          `json:"schema"`
	App      string          `json:"app"`
	Method   string          `json:"method"`
	Args     json.RawMessage `json:"args"`
	Value    json.RawMessage `json:"value"`
	Error    json.RawMessage `json:"error"`
	Stream   string          `json:"stream"`
}

// windowMessage is a whole window report.
type windowMessage struct {
	T string `json:"t"`
	hostcall.WindowState
}

type helloMessage struct {
	T        string `json:"t"`
	Protocol int    `json:"protocol"`
	Schema   string `json:"schema"`
	App      string `json:"app"`
}

type callMessage struct {
	T      string `json:"t"`
	Method string `json:"method"`
	Args   any    `json:"args"`
}

type bareMessage struct {
	T string `json:"t"`
}

type streamMessage struct {
	T      string `json:"t"`
	Stream string `json:"stream"`
}

// resultPrefix, the encoded value and `}` make a result. The client cuts exactly these off to
// decode the value once.
const resultPrefix = `{"t":"result","value":`

type errorMessage struct {
	T     string          `json:"t"`
	Error json.RawMessage `json:"error"`
}

type eventMessage struct {
	Channel string          `json:"channel"`
	Window  string          `json:"window,omitempty"`
	Focused bool            `json:"focused,omitempty"`
	Payload json.RawMessage `json:"payload"`
}
