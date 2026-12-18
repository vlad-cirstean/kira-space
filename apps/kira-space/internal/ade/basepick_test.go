package ade

import "testing"

func TestPickBase(t *testing.T) {
	tests := []struct {
		name    string
		current string
		cands   []baseCand
		want    string
	}{
		{"unique closer winner switches", "", []baseCand{{name: "", behind: 9}, {name: "feat/p", behind: 2}}, "feat/p"},
		{"tie keeps current", "feat/a", []baseCand{{name: "feat/a", behind: 3}, {name: "feat/b", behind: 3}}, "feat/a"},
		{"tie without current keeps current", "x", []baseCand{{name: "feat/a", behind: 3}, {name: "feat/b", behind: 3}}, "x"},
		{"zero distance non-current dropped", "", []baseCand{{name: "", behind: 4}, {name: "feat/p", behind: 0}}, ""},
		{"zero distance current kept", "feat/p", []baseCand{{name: "", behind: 4}, {name: "feat/p", behind: 0}}, "feat/p"},
		{"no candidates keeps current", "feat/p", nil, "feat/p"},
		{"tie goes to the candidate the tip contains", "feat/p", []baseCand{{name: "", behind: 1}, {name: "feat/p", behind: 1, ahead: 1}}, ""},
		{"tie of two contained candidates keeps current", "feat/p", []baseCand{{name: "", behind: 1}, {name: "feat/p", behind: 1}}, "feat/p"},
		{"main as current", "", []baseCand{{name: "", behind: 2}, {name: "feat/p", behind: 5}}, ""},
		{"main as winner", "feat/p", []baseCand{{name: "", behind: 2}, {name: "feat/p", behind: 5}}, ""},
	}
	for _, tc := range tests {
		t.Run(tc.name, func(t *testing.T) {
			if got := pickBase(tc.current, tc.cands); got != tc.want {
				t.Fatalf("pickBase(%q) = %q, want %q", tc.current, got, tc.want)
			}
		})
	}
}
