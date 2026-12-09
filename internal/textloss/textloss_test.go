package textloss

import (
	"slices"
	"testing"
)

func TestLost(t *testing.T) {
	cases := []struct {
		name, old, cur string
		fields         []string
		want           []string
	}{
		{"nothing lost", "Set `max` to 30 s.", "Set `max` 30 s.", nil, nil},
		{"number and backtick", "Timeout is 30 s in `cfg.go`.", "Timeout in file.", nil, []string{"30", "`cfg.go`", "cfg.go"}},
		{"negation counted", "Never retry; do not wait.", "Never retry; wait.", nil, []string{`negation "not" (1 to 0)`}},
		{"negation count kept", "No retry. Not twice.", "No retry; not twice.", nil, nil},
		{"schema field", "Fill reason and fact.", "Fill fact.", []string{"reason", "fact"}, []string{"field reason"}},
		{"template action", "Hello {{.Name}}.", "Hello.", nil, []string{"actions {{.Name}} changed to "}},
		{"paths and names are not tracked", "Use Postgres at a/b.", "Use it.", nil, nil},
	}
	for _, c := range cases {
		got := lost(c.old, c.cur, c.fields)
		if len(got) == 0 {
			got = nil
		}
		if !slices.Equal(got, c.want) {
			t.Errorf("%s: got %q, want %q", c.name, got, c.want)
		}
	}
}
