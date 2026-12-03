package model_test

import (
	"encoding/json"
	"strings"
	"testing"

	"github.com/google/go-cmp/cmp"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

// SortSpec codec accept half: a present-but-empty terms key must round-trip, unlike the absent case
// TestSortSpecUnmarshalRejectsInvalid pins.
func TestSortSpecAcceptsAnEmptyTermList(t *testing.T) {
	spec := model.SortSpec{Kind: "structured", Terms: []model.SortTerm{}}
	raw, err := json.Marshal(spec)
	if err != nil {
		t.Fatalf("Marshal: %v", err)
	}
	var got model.SortSpec
	if err := json.Unmarshal(raw, &got); err != nil {
		t.Fatalf("Unmarshal: %v", err)
	}
	if diff := cmp.Diff(spec, got); diff != "" {
		t.Errorf("round trip mismatch (-want +got):\n%s", diff)
	}
}

// The reject half; only raw JSON tells a missing `terms`/`text` key (invalid) from an empty one
// (valid); a bare null is rejected too.
func TestSortSpecUnmarshalRejectsInvalid(t *testing.T) {
	tests := []struct {
		name string
		json string
	}{
		{"unknown kind", `{"kind":"banana"}`},
		{"structured missing terms", `{"kind":"structured"}`},
		{"text missing text", `{"kind":"text"}`},
		{"text over 4096 chars", `{"kind":"text","text":"` + strings.Repeat("a", 4097) + `"}`},
		{"null", `null`},
	}
	for _, tt := range tests {
		t.Run(tt.name, func(t *testing.T) {
			var got model.SortSpec
			if err := json.Unmarshal([]byte(tt.json), &got); err == nil {
				t.Fatalf("Unmarshal(%s) = nil error, want an error", tt.json)
			}
		})
	}
}
