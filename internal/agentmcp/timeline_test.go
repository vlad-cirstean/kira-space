package agentmcp

import (
	"encoding/json"
	"strings"
	"testing"
)

func TestStepEntries(t *testing.T) {
	cases := []struct {
		name  string
		raw   string
		depth int
		want  string // substring of the refusal; empty is accepted
	}{
		{"one level of substeps", `[{"name":"Build","steps":[{"name":"unit","state":"done"},{"name":"lint","state":"skipped","reason":"none"}]}]`, 0, ""},
		{"a substep list has no substeps of its own", `[{"name":"unit","steps":[]}]`, 1, "one level only"},
		{"a substep of a substep", `[{"name":"Build","steps":[{"name":"unit","steps":[{"name":"x"}]}]}]`, 0, "steps[0].steps[0].steps: substeps have one level only"},
		{"skipped without a reason", `[{"name":"Build","steps":[{"name":"lint","state":"skipped"}]}]`, 0, ""},
		{"unknown state", `[{"name":"Build","state":"failed"}]`, 0, "state is one of pending, partial, done, skipped"},
		{"a name is unique within its own list", `[{"name":"A","steps":[{"name":"A"}]},{"name":"B"}]`, 0, ""},
		{"a duplicate in a substep list", `[{"name":"A","steps":[{"name":"x"},{"name":"x"}]}]`, 0, `"x" is used twice in steps[0].steps`},
		{"unknown field", `[{"name":"A","item":"x"}]`, 0, "no field item"},
	}
	for _, c := range cases {
		t.Run(c.name, func(t *testing.T) {
			_, msg := stepEntries(json.RawMessage(c.raw), c.depth, "steps")
			if (c.want == "") != (msg == "") || !strings.Contains(msg, c.want) {
				t.Errorf("refusal = %q, want %q", msg, c.want)
			}
		})
	}
	t.Run("an omitted steps differs from an empty one", func(t *testing.T) {
		got, msg := stepEntries(json.RawMessage(`[{"name":"A"},{"name":"B","steps":[]}]`), 0, "steps")
		if msg != "" || got[0].Steps != nil || got[1].Steps == nil || len(*got[1].Steps) != 0 {
			t.Errorf("entries = %+v (%q), want nil then empty steps", got, msg)
		}
	})
}

// Over-long goal and reason are refused with the limit, the length and the text.
func TestStepEntriesTooLong(t *testing.T) {
	_, msg := stepEntries(json.RawMessage(`[{"name":"A","goal":"`+strings.Repeat("é", maxStepGoal+5)+`"}]`), 0, "steps")
	if !strings.Contains(msg, "steps[0].goal is 505 characters, at most 500: ") {
		t.Errorf("refusal = %.80q", msg)
	}
}
