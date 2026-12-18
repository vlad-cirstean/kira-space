package ade

import "testing"

func TestPickBase(t *testing.T) {
	tests := []struct {
		name    string
		current string
		cands   []baseCand
		want    string
	}{
		{"unique closer winner switches", "", []baseCand{{"", 9}, {"feat/p", 2}}, "feat/p"},
		{"tie keeps current", "feat/a", []baseCand{{"feat/a", 3}, {"feat/b", 3}}, "feat/a"},
		{"tie without current keeps current", "x", []baseCand{{"feat/a", 3}, {"feat/b", 3}}, "x"},
		{"zero distance non-current dropped", "", []baseCand{{"", 4}, {"feat/p", 0}}, ""},
		{"zero distance current kept", "feat/p", []baseCand{{"", 4}, {"feat/p", 0}}, "feat/p"},
		{"no candidates keeps current", "feat/p", nil, "feat/p"},
		{"main as current", "", []baseCand{{"", 2}, {"feat/p", 5}}, ""},
		{"main as winner", "feat/p", []baseCand{{"", 2}, {"feat/p", 5}}, ""},
	}
	for _, tc := range tests {
		t.Run(tc.name, func(t *testing.T) {
			if got := pickBase(tc.current, tc.cands); got != tc.want {
				t.Fatalf("pickBase(%q) = %q, want %q", tc.current, got, tc.want)
			}
		})
	}
}
