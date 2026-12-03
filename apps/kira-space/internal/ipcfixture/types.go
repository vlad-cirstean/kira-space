package ipcfixture

import "encoding/json"

// ControlSnapshot mirrors tests/ipc/support/types.ts. Args/Response are raw JSON: call sites marshal their
// bridge struct, and json.RawMessage keeps its field order in the fixture (write.go's second trap).
// omitempty matches JSON.stringify dropping `undefined`.
type ControlSnapshot struct {
	Channel  string          `json:"channel"`
	Args     json.RawMessage `json:"args,omitempty"`
	Response json.RawMessage `json:"response,omitempty"`
}

// PortSnapshot mirrors tests/ipc/support/types.ts's PortSnapshot.
type PortSnapshot struct {
	Op       string          `json:"op"`
	Payload  json.RawMessage `json:"payload"`
	Response json.RawMessage `json:"response,omitempty"`
	DelayMs  *int            `json:"delayMs,omitempty"`
}

// rawJSON marshals v with HTML-escaping disabled (write.go's first trap — the fixtures contain SQL
// and JSON text) and panics on a marshal failure, which every caller here can only hit by passing
// a value encoding/json genuinely cannot encode — a programmer error, not a runtime condition a
// fixture-generating test should recover from.
func rawJSON(v any) json.RawMessage {
	if v == nil {
		return nil
	}
	var buf []byte
	buf = mustMarshalNoEscape(v)
	return json.RawMessage(buf)
}
