package model

import (
	"bytes"
	"encoding/json"
	"fmt"

	"github.com/kirathecat/kira-studio/internal/jsonx"
)

// A map would randomise that order on every run.
type RowValues []RowValue

// RowValue is one entry of a RowValues, preserving its position in the original JSON object.
type RowValue struct {
	Name  string
	Value *string
}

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

// MutationPlan is domain/mutations.ts's MutationPlan — adapter-side only, always one table.
type MutationPlan struct {
	Path NodePath
	Ops  []MutationRowOp
}

// MutationResult is domain/mutations.ts's MutationResult.
type MutationResult struct {
	AffectedRows int `json:"affectedRows"`
}
