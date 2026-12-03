package dbmcpflow

import (
	"encoding/json"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
)

type viewStage struct {
	Raw  string        `json:"raw"`
	View *execcmd.View `json:"view"`
}

type viewPayload struct {
	Raw   string         `json:"raw"`
	View  *execcmd.View  `json:"view"`
	Notes []execcmd.Note `json:"notes"`
	Stage *viewStage     `json:"stage"`
}

// firstStage decodes the stage of an exec.run card payload; the payload must carry a view.
func firstStage(t *testing.T, payload []byte) viewStage {
	t.Helper()
	var p viewPayload
	if err := json.Unmarshal(payload, &p); err != nil || p.Stage == nil {
		t.Fatalf("payload has no stage: %v %s", err, payload)
	}
	if bytesHasKey(payload, `"argv"`) {
		t.Fatalf("payload still carries argv: %s", payload)
	}
	return *p.Stage
}

func bytesHasKey(b []byte, key string) bool { return strings.Contains(string(b), key) }

func cardNotes(t *testing.T, payload []byte) []execcmd.Note {
	t.Helper()
	var p viewPayload
	if err := json.Unmarshal(payload, &p); err != nil {
		t.Fatal(err)
	}
	return p.Notes
}

// assertNoteArgs checks each outside note carries the flag as written and the view holds a flag token with that text.
func assertNoteArgs(t *testing.T, payload []byte, want ...string) {
	t.Helper()
	var p viewPayload
	if err := json.Unmarshal(payload, &p); err != nil || p.View == nil {
		t.Fatalf("outside payload has no view: %v", err)
	}
	if len(p.Notes) != len(want) {
		t.Fatalf("notes = %v, want %d", p.Notes, len(want))
	}
	for i, n := range p.Notes {
		if n.Arg != want[i] {
			t.Errorf("note %s arg = %q, want %q", n.Flag, n.Arg, want[i])
		}
		if !slices.ContainsFunc(p.View.Tokens, func(tk execcmd.Token) bool { return tk.Kind == execcmd.KindFlag && tk.Text == n.Arg }) {
			t.Errorf("note %s: the view has no flag token %q", n.Flag, n.Arg)
		}
	}
}

// textOf joins tokens as the card writes them: a space before every token that does not Join.
func textOf(toks []execcmd.Token) string {
	var sb strings.Builder
	for i, tk := range toks {
		if i > 0 && !tk.Join {
			sb.WriteByte(' ')
		}
		sb.WriteString(tk.Text)
	}
	return sb.String()
}

// field returns the view's field with id.
func field(t *testing.T, v *execcmd.View, id string) execcmd.Field {
	t.Helper()
	for _, f := range v.Fields {
		if f.ID == id {
			return f
		}
	}
	t.Fatalf("no field %q in %q", id, v.Raw)
	return execcmd.Field{}
}

// hasField reports whether the view holds a field with id.
func hasField(v *execcmd.View, id string) bool {
	for _, f := range v.Fields {
		if f.ID == id {
			return true
		}
	}
	return false
}

// fieldText is the field's values as the card writes them, joined by `|`.
func fieldText(f execcmd.Field) string {
	vals := make([]string, len(f.Values))
	for i, v := range f.Values {
		vals[i] = textOf(v.Parts)
	}
	return strings.Join(vals, "|")
}

// rawLines is the raw view's lines: tokens joined, a break before each wrapped token.
func rawLines(v *execcmd.View) []string {
	var out []string
	var cur strings.Builder
	for i, tk := range v.Tokens {
		if tk.Wrap {
			out = append(out, cur.String())
			cur.Reset()
		} else if i > 0 && !tk.Join {
			cur.WriteByte(' ')
		}
		cur.WriteString(tk.Text)
	}
	return append(out, cur.String())
}

// fieldGroup is the field's layout group and value shape, `group/shape`.
func fieldGroup(f execcmd.Field) string { return f.Group + "/" + string(f.Shape) }

// valueTone is the tone of the field's i-th value; empty is neutral.
func valueTone(f execcmd.Field, i int) execcmd.Tone { return f.Values[i].Tone }

// partKinds lists the kinds of the value's parts.
func partKinds(v execcmd.FieldValue) string {
	kinds := make([]string, len(v.Parts))
	for i, p := range v.Parts {
		kinds[i] = string(p.Kind)
	}
	return strings.Join(kinds, " ")
}

// fieldNote is the note of the field's first value.
func fieldNote(f execcmd.Field) string { return f.Values[0].Note }

// hasPart reports whether the view holds a field part or token of kind with exactly text.
func hasPart(v *execcmd.View, kind execcmd.TokenKind, text string) bool {
	for _, f := range v.Fields {
		for _, val := range f.Values {
			for _, p := range val.Parts {
				if p.Kind == kind && p.Text == text {
					return true
				}
			}
		}
	}
	for _, tk := range v.Tokens {
		if tk.Kind == kind && tk.Text == text {
			return true
		}
	}
	return false
}

// fieldOrder is the view's field ids in card order, joined by a space.
func fieldOrder(v *execcmd.View) string {
	ids := make([]string, len(v.Fields))
	for i, f := range v.Fields {
		ids[i] = f.ID
	}
	return strings.Join(ids, " ")
}
