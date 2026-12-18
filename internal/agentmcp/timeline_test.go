package agentmcp

import (
	"encoding/json"
	"slices"
	"strings"
	"testing"
	"unicode/utf8"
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
			_, msg := stepEntries(json.RawMessage(c.raw), c.depth, "steps", new(cuts))
			if (c.want == "") != (msg == "") || !strings.Contains(msg, c.want) {
				t.Errorf("refusal = %q, want %q", msg, c.want)
			}
		})
	}
	t.Run("an omitted steps differs from an empty one", func(t *testing.T) {
		got, msg := stepEntries(json.RawMessage(`[{"name":"A"},{"name":"B","steps":[]}]`), 0, "steps", new(cuts))
		if msg != "" || got[0].Steps != nil || got[1].Steps == nil || len(*got[1].Steps) != 0 {
			t.Errorf("entries = %+v (%q), want nil then empty steps", got, msg)
		}
	})
}

// Over-long goal and reason are cut with a note, never refused.
func TestStepEntriesCutText(t *testing.T) {
	long := strings.Repeat("é", maxStepGoal+5)
	var c cuts
	got, msg := stepEntries(json.RawMessage(`[{"name":"A","goal":"`+long+`","reason":"`+strings.Repeat("r", maxReasonRunes+1)+`"}]`), 0, "steps", &c)
	if msg != "" || len(got) != 1 {
		t.Fatalf("entries = %v, refusal %q", got, msg)
	}
	if n := utf8.RuneCountInString(got[0].Goal); n != maxStepGoal || !strings.HasSuffix(got[0].Goal, "…") {
		t.Errorf("goal = %d runes, %q", n, got[0].Goal[len(got[0].Goal)-4:])
	}
	if want := []string{"note: steps[0].goal cut to 500 characters.", "note: steps[0].reason cut to 1000 characters."}; !slices.Equal([]string(c), want) {
		t.Errorf("notes = %v, want %v", c, want)
	}
}
