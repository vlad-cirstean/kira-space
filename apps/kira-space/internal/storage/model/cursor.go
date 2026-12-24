package model

import (
	"encoding/json"
	"fmt"
	"slices"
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
