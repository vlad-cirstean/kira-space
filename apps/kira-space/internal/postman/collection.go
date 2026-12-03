// Package postman reads and writes Postman Collection v2.1, stdlib-only; objects read are kept
// verbatim minus `item`, so export re-emits unmodelled members.
package postman

import (
	"bytes"
	"encoding/json"
	"strconv"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// SchemaURL is what export always writes for info.schema: v2.1, the string Postman's exporter
// writes and importer checks.
const SchemaURL = "https://schema.getpostman.com/json/collection/v2.1.0/collection.json"

// ItemKind discriminates row kinds; Postman has no `type`: a folder has an `item` member, a request
// a `request` member.
type ItemKind string

const (
	KindFolder  ItemKind = "folder"
	KindRequest ItemKind = "request"
)

const RootParent = -1

// Item is one row of the flattened depth-first tree, so Parent is always an index below its own.
type Item struct {
	// Parent indexes Tree.Items, or is RootParent.
	Parent int
	Kind   ItemKind
	Name   string
	// Order is the dense index within the parent's `item[]`.
	Order int
	// Protocol is this app's own 'http' or 'grpc'; empty from Parse, as Postman cannot represent
	// gRPC.
	Protocol string
	// Request is meaningful only for KindRequest with Protocol != 'grpc'.
	Request model.SavedRequest
	// Origin is the Postman item verbatim minus its `item` array.
	Origin map[string]json.RawMessage
}

// Tree is one collection: name, origin object, flat ordered items, collection-level variables.
type Tree struct {
	Name string
	// Origin is the collection object minus `item`, `info.name` and `variable` (promoted to
	// Variables); '{}' for one created here.
	Origin map[string]json.RawMessage
	Items  []Item
	// Variables is the collection's top-level `variable[]`; a folder's or item's own `variable`
	// stays inert in its Origin.
	Variables []Variable
	// Report is what Parse observed; Write leaves it zero.
	Report Report
}

// Variable is one collection-level `variable[]` entry.
type Variable struct {
	Name  string
	Value string
	// Secret is Type == "secret"; unverified against a real export, so any other Type is
	// non-secret, not refused.
	Secret bool
	// Type preserves the original `type` string so an unrecognised one survives export; "" for a
	// variable created here.
	Type string
	// Description is a variable's description, read leniently (string or object "content") and
	// re-emitted as a string.
	Description string
}

// The eight warning kinds, one per importer decision, counted not listed per item.
const (
	WarnScriptsInert      = "scripts_inert"
	WarnAuthInert         = "auth_inert"
	WarnVariablesInert    = "variables_inert"
	WarnGraphQLBody       = "graphql_body"
	WarnUnsupportedMethod = "unsupported_method"
	WarnUnresolvedFile    = "unresolved_file"
	WarnInlineFileContent = "inline_file_content"
	WarnMalformedItem     = "malformed_item" // item entry is not a JSON object
	// WarnVariablesImported counts promoted collection variables, no longer inert.
	WarnVariablesImported = "variables_imported"
	// WarnDisabledBody counts disabled bodies: Postman keeps one unsent, this app would send it.
	WarnDisabledBody = "disabled_body"
	// WarnDisabledVariables counts variables Postman marks disabled; the app has no per-variable
	// flag, so they are skipped.
	WarnDisabledVariables = "disabled_variables"
	// WarnEmptyValues counts imported variables with an empty value: Postman exports only shared
	// values, so unshared ones arrive as bare keys.
	WarnEmptyValues = "empty_values"
	// WarnUnnamedVariables counts variables with no usable key, imported as unnamed_<n>.
	WarnUnnamedVariables = "unnamed_variables"
	// WarnMissingRequest counts items with neither `item` nor `request`, imported as empty GET
	// requests.
	WarnMissingRequest = "missing_request"
)

// Report is what Parse counted; the per-kind messages are UI text at the bridge.
type Report struct {
	Folders  int
	Requests int
	Warnings map[string]int
}

func (r *Report) warn(kind string) { r.warnN(kind, 1) }

func (r *Report) warnN(kind string, n int) {
	if r.Warnings == nil {
		r.Warnings = map[string]int{}
	}
	r.Warnings[kind] += n
}

// mustRaw marshals with HTML escaping off: the default escapes '<', '>' and '&', which would reach
// the written file through nested RawMessage copies.
func mustRaw(v any) json.RawMessage {
	var buf bytes.Buffer
	enc := json.NewEncoder(&buf)
	enc.SetEscapeHTML(false)
	if err := enc.Encode(v); err != nil {
		return json.RawMessage(`null`)
	}
	return json.RawMessage(bytes.TrimRight(buf.Bytes(), "\n"))
}

// decodeString reports whether raw is a JSON string and its value; never errors.
func decodeString(raw json.RawMessage) (string, bool) {
	if len(raw) == 0 || raw[0] != '"' {
		return "", false
	}
	var s string
	if err := json.Unmarshal(raw, &s); err != nil {
		return "", false
	}
	return s, true
}

// decodeScalarString accepts a string, number or boolean as literal text: `variable.value` and
// `url.port` are untyped, and numeric ports occur in real exports.
func decodeScalarString(raw json.RawMessage) (string, bool) {
	if s, ok := decodeString(raw); ok {
		return s, true
	}
	if len(raw) == 0 {
		return "", false
	}
	switch raw[0] {
	case 't', 'f':
		var b bool
		if err := json.Unmarshal(raw, &b); err != nil {
			return "", false
		}
		return strconv.FormatBool(b), true
	case '-', '0', '1', '2', '3', '4', '5', '6', '7', '8', '9':
		var n json.Number
		if err := json.Unmarshal(raw, &n); err != nil {
			return "", false
		}
		return n.String(), true
	}
	return "", false
}

// decodeDescription accepts a plain string or an object with "content" and gives "" otherwise,
// rather than refusing the variable.
func decodeDescription(raw json.RawMessage) string {
	if s, ok := decodeString(raw); ok {
		return s
	}
	if obj := decodeObject(raw); obj != nil {
		if s, ok := decodeString(obj["content"]); ok {
			return s
		}
	}
	return ""
}

func decodeBool(raw json.RawMessage) (bool, bool) {
	if len(raw) == 0 {
		return false, false
	}
	var b bool
	if err := json.Unmarshal(raw, &b); err != nil {
		return false, false
	}
	return b, true
}

func decodeObject(raw json.RawMessage) map[string]json.RawMessage {
	if len(raw) == 0 || raw[0] != '{' {
		return nil
	}
	var obj map[string]json.RawMessage
	if err := json.Unmarshal(raw, &obj); err != nil {
		return nil
	}
	return obj
}

func decodeArray(raw json.RawMessage) []json.RawMessage {
	if len(raw) == 0 || raw[0] != '[' {
		return nil
	}
	var arr []json.RawMessage
	if err := json.Unmarshal(raw, &arr); err != nil {
		return nil
	}
	return arr
}

// cloneOrigin copies a member map so a caller's shedding never mutates a shared one.
func cloneOrigin(src map[string]json.RawMessage) map[string]json.RawMessage {
	out := make(map[string]json.RawMessage, len(src))
	for k, v := range src {
		out[k] = v
	}
	return out
}
