package keptvars

import "encoding/json"

// Kinds of kept variable, as written in a reference: {{plain.x}} and {{secret.x}}.
const (
	KindPlain  = "plain"
	KindSecret = "secret"
)

// Describe reports a value's compact size, JSON type and item count without storing it; the error
// is Put's.
func Describe(raw json.RawMessage) (typ string, items, bytes int, err error) {
	compact, typ, items, err := analyze(raw)
	return typ, items, len(compact), err
}
