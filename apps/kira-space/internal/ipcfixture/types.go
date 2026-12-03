package ipcfixture

import "encoding/json"

// ControlSnapshot mirrors tests/ipc/support/types.ts; Args/Response are raw JSON so call sites keep
// field order (write.go's second trap); omitempty matches JSON.stringify dropping `undefined`.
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

// rawJSON marshals v with HTML escaping off (write.go's first trap) and panics on a marshal
// failure, a programmer error.
func rawJSON(v any) json.RawMessage {
	if v == nil {
		return nil
	}
	var buf []byte
	buf = mustMarshalNoEscape(v)
	return json.RawMessage(buf)
}
