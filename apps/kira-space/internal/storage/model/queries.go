package model

import (
	"encoding/json"
	"fmt"
	"strings"

	"github.com/kirathecat/kira-studio/internal/jsonx"
)

// SortTerm is one entry of a structured SortSpec's terms.
type SortTerm struct {
	Column    string `json:"column"`
	Direction string `json:"direction"` // "asc" | "desc"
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

// FilterBody is queries.ts's filterBodySchema — a saved_queries row of kind 'filter'.
type FilterBody struct {
	Where   *string   `json:"where"`
	OrderBy *SortSpec `json:"orderBy"`
}

// ConsoleBody is queries.ts's consoleBodySchema — a saved_queries row of kind 'console'.
type ConsoleBody struct {
	Text string `json:"text"`
}

// SavedQuery mirrors queries.ts's savedQuerySchema.
type SavedQuery struct {
	ID           string          `json:"id"`
	ConnectionID string          `json:"connectionId"`
	Path         string          `json:"path"`
	Name         string          `json:"name"`
	Kind         string          `json:"kind"`
	Body         json.RawMessage `json:"body"`
	Pinned       bool            `json:"pinned"`
	CreatedAt    string          `json:"createdAt"`
	UsedAt       *string         `json:"usedAt"`
}

// SavedQueryPatch is queries.ts's updateSavedQuery patch shape.
type SavedQueryPatch struct {
	Name   *string
	Pinned *bool
}

// FilterHistoryEntry mirrors queries.ts's filterHistoryEntrySchema.
type FilterHistoryEntry struct {
	ID           string    `json:"id"`
	ConnectionID string    `json:"connectionId"`
	Path         string    `json:"path"`
	Where        *string   `json:"where"`
	OrderBy      *SortSpec `json:"orderBy"`
	UsedAt       string    `json:"usedAt"`
}

// ValidSavedQueryName mirrors queries.ts's savedQueryBase name field: trimmed, 1..120 chars.
func ValidSavedQueryName(name string) error {
	trimmed := strings.TrimSpace(name)
	if trimmed == "" {
		return fmt.Errorf("model: saved query name must not be empty")
	}
	if UTF16Len(trimmed) > 120 {
		return fmt.Errorf("model: saved query name exceeds 120 characters")
	}
	return nil
}

// Condition ops; the structured filter of an MCP browse. Mirrors packages/shared/domain/dbmcp.ts.
const (
	CondEq      = "eq"
	CondNe      = "ne"
	CondLt      = "lt"
	CondLte     = "lte"
	CondGt      = "gt"
	CondGte     = "gte"
	CondIn      = "in"
	CondLike    = "like"
	CondIsNull  = "isNull"
	CondNotNull = "notNull"
)

// Condition is one structured column comparison; Values hold string, bool or json.Number: none for
// isNull/notNull, several for in, else one.
type Condition struct {
	Column string
	Op     string
	Values []any
}
