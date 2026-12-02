package dbmcpflow

import (
	"encoding/json"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/execcmd"
)

type viewStage struct {
	Raw  string        `json:"raw"`
	View *execcmd.View `json:"view"`
}

type viewPayload struct {
	Raw    string         `json:"raw"`
	Notes  []execcmd.Note `json:"notes"`
	Stages [][]viewStage  `json:"stages"`
}

// firstStage decodes the first stage of an exec.run card payload; the payload must carry a view.
func firstStage(t *testing.T, payload []byte) viewStage {
	t.Helper()
	var p viewPayload
	if err := json.Unmarshal(payload, &p); err != nil || len(p.Stages) == 0 || len(p.Stages[0]) == 0 {
		t.Fatalf("payload has no stage: %v %s", err, payload)
	}
	if bytesHasKey(payload, `"argv"`) {
		t.Fatalf("payload still carries argv: %s", payload)
	}
	return p.Stages[0][0]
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

// part returns the tokens of one part.
func part(v *execcmd.View, p execcmd.Part) []execcmd.Token {
	var out []execcmd.Token
	for _, tk := range v.Tokens {
		if tk.Part == p {
			out = append(out, tk)
		}
	}
	return out
}

// flagTok returns the flag token with canonical name flag (the first one).
func flagTok(t *testing.T, v *execcmd.View, flag string) execcmd.Token {
	t.Helper()
	for _, tk := range v.Tokens {
		if tk.Kind == execcmd.KindFlag && tk.Flag == flag {
			return tk
		}
	}
	t.Fatalf("no flag token %q in %q", flag, v.Raw)
	return execcmd.Token{}
}

// hasTok reports whether the view holds a token of kind with exactly text.
func hasTok(v *execcmd.View, kind execcmd.TokenKind, text string) bool {
	for _, tk := range v.Tokens {
		if tk.Kind == kind && tk.Text == text {
			return true
		}
	}
	return false
}
