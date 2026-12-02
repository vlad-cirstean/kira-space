package keptvars

import "encoding/json"

// Kinds of kept variable, as written in a reference: {{plain.x}} and {{secret.x}}.
const (
	KindPlain  = "plain"
	KindSecret = "secret"
)

// Describe reports what a value is without storing it: its compact size, JSON type and item count. The
// error is the one Put would give.
func Describe(raw json.RawMessage) (typ string, items, bytes int, err error) {
	compact, typ, items, err := analyze(raw)
	return typ, items, len(compact), err
}
