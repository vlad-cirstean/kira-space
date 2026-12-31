// The types with their own JSON, copied with their methods from the originals; the rest of the
// package is generated.

package model

import (
	"bytes"
	"encoding/json"
	"fmt"
	"slices"
	"unicode/utf16"

	"github.com/kirathecat/kira-studio/internal/jsonx"
)

// PageCursor is a discriminated union like SortSpec (queries.go): the struct holds all arms'
// fields, marshalling emits the matching Mode, unmarshalling rejects a wrong field.
type PageCursor struct {
	Mode   string // "offset" | "after" | "before"
	Offset int    // offset only
	Token  string // after | before only
}

func (c PageCursor) MarshalJSON() ([]byte, error) {
	switch c.Mode {
	case "offset":
		return json.Marshal(struct {
			Mode   string `json:"mode"`
			Offset int    `json:"offset"`
		}{Mode: "offset", Offset: c.Offset})
	case "after", "before":
		return json.Marshal(struct {
			Mode  string `json:"mode"`
			Token string `json:"token"`
		}{Mode: c.Mode, Token: c.Token})
	default:
		return nil, fmt.Errorf("model: PageCursor: invalid mode %q", c.Mode)
	}
}

func (c *PageCursor) UnmarshalJSON(data []byte) error {
	var probe struct {
		Mode   string          `json:"mode"`
		Offset json.RawMessage `json:"offset"`
		Token  json.RawMessage `json:"token"`
	}
	if err := json.Unmarshal(data, &probe); err != nil {
		return err
	}
	switch probe.Mode {
	case "offset":
		if probe.Offset == nil {
			return fmt.Errorf("model: PageCursor: offset mode missing offset")
		}
		var offset int
		if err := json.Unmarshal(probe.Offset, &offset); err != nil {
			return fmt.Errorf("model: PageCursor: invalid offset: %w", err)
		}
		if offset < 0 {
			return fmt.Errorf("model: PageCursor: offset must be >= 0")
		}
		*c = PageCursor{Mode: "offset", Offset: offset}
		return nil
	case "after", "before":
		if probe.Token == nil {
			return fmt.Errorf("model: PageCursor: %s mode missing token", probe.Mode)
		}
		var token string
		if err := json.Unmarshal(probe.Token, &token); err != nil {
			return fmt.Errorf("model: PageCursor: invalid token: %w", err)
		}
		*c = PageCursor{Mode: probe.Mode, Token: token}
		return nil
	default:
		return fmt.Errorf("model: PageCursor: unknown mode %q", probe.Mode)
	}
}

// CheckKeys refuses a key the cursor's mode does not have (jsonx.KeyChecker).
func (PageCursor) CheckKeys(data json.RawMessage) error {
	return checkArmKeys(data, "mode", map[string][]string{
		"offset": {"offset"}, "after": {"token"}, "before": {"token"},
	})
}

// checkArmKeys refuses a union object holding a key that is neither tag nor one of its arm's.
func checkArmKeys(data json.RawMessage, tag string, arms map[string][]string) error {
	var object map[string]json.RawMessage
	if err := json.Unmarshal(data, &object); err != nil {
		return err
	}
	var arm string
	if err := json.Unmarshal(object[tag], &arm); err != nil {
		return fmt.Errorf("model: missing %s", tag)
	}
	for key := range object {
		if key != tag && !slices.Contains(arms[arm], key) {
			return fmt.Errorf("json: unknown field %q", key)
		}
	}
	return nil
}

// The custom codec never emits the other arm's key and rejects a value carrying neither.
type SortSpec struct {
	Kind  string     // "structured" | "text"
	Terms []SortTerm // structured only
	Text  string     // text only, <= 4096 UTF-16 units
}

const maxSortSpecText = 4096

func (s SortSpec) MarshalJSON() ([]byte, error) {
	switch s.Kind {
	case "structured":
		return json.Marshal(struct {
			Kind  string     `json:"kind"`
			Terms []SortTerm `json:"terms"`
		}{Kind: "structured", Terms: s.Terms})
	case "text":
		return json.Marshal(struct {
			Kind string `json:"kind"`
			Text string `json:"text"`
		}{Kind: "text", Text: s.Text})
	default:
		return nil, fmt.Errorf("model: SortSpec: invalid kind %q", s.Kind)
	}
}

func (s *SortSpec) UnmarshalJSON(data []byte) error {
	var probe struct {
		Kind  string          `json:"kind"`
		Terms json.RawMessage `json:"terms"`
		Text  json.RawMessage `json:"text"`
	}
	if err := json.Unmarshal(data, &probe); err != nil {
		return err
	}
	switch probe.Kind {
	case "structured":
		if probe.Terms == nil {
			return fmt.Errorf("model: SortSpec: structured kind missing terms")
		}
		var terms []SortTerm
		if err := json.Unmarshal(probe.Terms, &terms); err != nil {
			return fmt.Errorf("model: SortSpec: invalid terms: %w", err)
		}
		s.Kind, s.Terms, s.Text = "structured", terms, ""
		return nil
	case "text":
		if probe.Text == nil {
			return fmt.Errorf("model: SortSpec: text kind missing text")
		}
		var text string
		if err := json.Unmarshal(probe.Text, &text); err != nil {
			return fmt.Errorf("model: SortSpec: invalid text: %w", err)
		}
		if UTF16Len(text) > maxSortSpecText {
			return fmt.Errorf("model: SortSpec: text exceeds %d characters", maxSortSpecText)
		}
		s.Kind, s.Terms, s.Text = "text", nil, text
		return nil
	default:
		return fmt.Errorf("model: SortSpec: unknown kind %q", probe.Kind)
	}
}

// CheckKeys refuses a key the sort's kind, or one of its terms, does not have
// (jsonx.KeyChecker).
func (SortSpec) CheckKeys(data json.RawMessage) error {
	if err := checkArmKeys(data, "kind", map[string][]string{"structured": {"terms"}, "text": {"text"}}); err != nil {
		return err
	}
	var probe struct {
		Terms json.RawMessage `json:"terms"`
	}
	if err := json.Unmarshal(data, &probe); err != nil || probe.Terms == nil {
		return err
	}
	var terms []SortTerm
	return jsonx.Strict(probe.Terms, &terms)
}

// A map would randomise that order on every run.
type RowValues []RowValue

// Get returns the value for name and whether it was present, like a map lookup.
func (r RowValues) Get(name string) (*string, bool) {
	for _, v := range r {
		if v.Name == name {
			return v.Value, true
		}
	}
	return nil, false
}

// Names returns the column names in their original wire order.
func (r RowValues) Names() []string {
	names := make([]string, len(r))
	for i, v := range r {
		names[i] = v.Name
	}
	return names
}

func (r RowValues) MarshalJSON() ([]byte, error) {
	pairs := make([]jsonx.Pair, len(r))
	for i, v := range r {
		pairs[i] = jsonx.Pair{Name: v.Name, Value: v.Value}
	}
	return jsonx.MarshalOrderedObject(pairs)
}

// UnmarshalJSON reads json.Decoder's token stream to keep the wire's key order, why this type
// exists (A4).
func (r *RowValues) UnmarshalJSON(data []byte) error {
	dec := json.NewDecoder(bytes.NewReader(data))
	tok, err := dec.Token()
	if err != nil {
		return fmt.Errorf("model: RowValues: %w", err)
	}
	delim, ok := tok.(json.Delim)
	if !ok || delim != '{' {
		return fmt.Errorf("model: RowValues: expected a JSON object")
	}
	var out RowValues
	for dec.More() {
		keyTok, err := dec.Token()
		if err != nil {
			return fmt.Errorf("model: RowValues: %w", err)
		}
		key, ok := keyTok.(string)
		if !ok {
			return fmt.Errorf("model: RowValues: expected a string key")
		}
		var value *string
		if err := dec.Decode(&value); err != nil {
			return fmt.Errorf("model: RowValues: key %q: %w", key, err)
		}
		out = append(out, RowValue{Name: key, Value: value})
	}
	if _, err := dec.Token(); err != nil {
		return fmt.Errorf("model: RowValues: %w", err)
	}
	*r = out
	return nil
}

// MutationRowOp mirrors mutations.ts's discriminated union: Key/Changes (update), Key (delete) or
// Values (insert) per Kind.
type MutationRowOp struct {
	Kind    string // "update" | "insert" | "delete"
	Key     RowValues
	Changes RowValues
	Values  RowValues
	// Expect (update, delete) holds loaded values to guard; relational adapters add them to the
	// WHERE, a mismatch is E_CONFLICT.
	Expect RowValues
}

func (op MutationRowOp) MarshalJSON() ([]byte, error) {
	switch op.Kind {
	case "update":
		return json.Marshal(struct {
			Kind    string    `json:"kind"`
			Key     RowValues `json:"key"`
			Changes RowValues `json:"changes"`
			Expect  RowValues `json:"expect,omitempty"`
		}{Kind: "update", Key: op.Key, Changes: op.Changes, Expect: op.Expect})
	case "insert":
		return json.Marshal(struct {
			Kind   string    `json:"kind"`
			Values RowValues `json:"values"`
		}{Kind: "insert", Values: op.Values})
	case "delete":
		return json.Marshal(struct {
			Kind   string    `json:"kind"`
			Key    RowValues `json:"key"`
			Expect RowValues `json:"expect,omitempty"`
		}{Kind: "delete", Key: op.Key, Expect: op.Expect})
	default:
		return nil, fmt.Errorf("model: MutationRowOp: invalid kind %q", op.Kind)
	}
}

func (op *MutationRowOp) UnmarshalJSON(data []byte) error {
	var probe struct {
		Kind    string          `json:"kind"`
		Key     json.RawMessage `json:"key"`
		Changes json.RawMessage `json:"changes"`
		Values  json.RawMessage `json:"values"`
		Expect  json.RawMessage `json:"expect"`
	}
	if err := json.Unmarshal(data, &probe); err != nil {
		return err
	}
	switch probe.Kind {
	case "update":
		var key, changes RowValues
		if err := json.Unmarshal(probe.Key, &key); err != nil {
			return fmt.Errorf("model: MutationRowOp: update: key: %w", err)
		}
		if err := json.Unmarshal(probe.Changes, &changes); err != nil {
			return fmt.Errorf("model: MutationRowOp: update: changes: %w", err)
		}
		expect, err := unmarshalExpect(probe.Expect)
		if err != nil {
			return fmt.Errorf("model: MutationRowOp: update: expect: %w", err)
		}
		*op = MutationRowOp{Kind: "update", Key: key, Changes: changes, Expect: expect}
	case "insert":
		var values RowValues
		if err := json.Unmarshal(probe.Values, &values); err != nil {
			return fmt.Errorf("model: MutationRowOp: insert: values: %w", err)
		}
		*op = MutationRowOp{Kind: "insert", Values: values}
	case "delete":
		var key RowValues
		if err := json.Unmarshal(probe.Key, &key); err != nil {
			return fmt.Errorf("model: MutationRowOp: delete: key: %w", err)
		}
		expect, err := unmarshalExpect(probe.Expect)
		if err != nil {
			return fmt.Errorf("model: MutationRowOp: delete: expect: %w", err)
		}
		*op = MutationRowOp{Kind: "delete", Key: key, Expect: expect}
	default:
		return fmt.Errorf("model: MutationRowOp: unknown kind %q", probe.Kind)
	}
	return nil
}

// CheckKeys refuses a key the op's kind does not have (jsonx.KeyChecker); the row values'
// keys are column names, so they stay free.
func (MutationRowOp) CheckKeys(data json.RawMessage) error {
	return checkArmKeys(data, "kind", map[string][]string{
		"update": {"key", "changes", "expect"}, "insert": {"values"}, "delete": {"key", "expect"},
	})
}

func unmarshalExpect(raw json.RawMessage) (RowValues, error) {
	if len(raw) == 0 {
		return nil, nil
	}
	var expect RowValues
	if err := json.Unmarshal(raw, &expect); err != nil {
		return nil, err
	}
	return expect, nil
}

// UTF16Len counts s in UTF-16 code units, the unit zod's .max() counts in and the one length rule
// for zod-mirrored caps.
func UTF16Len(s string) int {
	n := 0
	for _, r := range s {
		if u := utf16.RuneLen(r); u > 0 {
			n += u
		} else {
			n++
		}
	}
	return n
}
