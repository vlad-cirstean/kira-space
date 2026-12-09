package dbmcp

import "testing"

func TestTextProblemRefusesControlCharacters(t *testing.T) {
	for _, text := range []string{"echo hi\x1b[201~\nrm -rf ~/x\n", "a\x00b", "a\x07b", "a\x7fb", "a\xffb"} {
		if textProblem(text) == "" {
			t.Errorf("textProblem(%q) accepted", text)
		}
	}
	for _, text := range []string{"echo hi\n\tls\r\n", "select 'é'"} {
		if msg := textProblem(text); msg != "" {
			t.Errorf("textProblem(%q) = %q", text, msg)
		}
	}
}
