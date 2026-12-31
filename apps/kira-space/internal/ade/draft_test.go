package ade

import "testing"

func TestDraft(t *testing.T) {
	for _, c := range []struct {
		name   string
		writes []string
		count  int
	}{
		{"typed and submitted", []string{"hi", "\r"}, 0},
		{"erased", []string{"hi", "\x7f\x7f\x7f"}, 0},
		{"cleared by ctrl-c and ctrl-u", []string{"a\x03", "b\x15"}, 0},
		{"backslash enter continues", []string{"a\\", "\r"}, 2},
		{"erased backslash submits", []string{"a\\\x7f\r"}, 0},
		{"alt enter inserts a line", []string{"a\x1b\r"}, 1},
		{"paste keeps its enters", []string{"\x1b[200~a\r\nb\x1b[201~"}, 4},
		{"paste split over writes", []string{"\x1b[20", "0~a\r\x1b[2", "01~"}, 2},
		{"focus, arrows and mouse", []string{"\x1b[I\x1b[O\x1b[A\x1bOB\x1b[<0;3;4M\x1b[M !!"}, 0},
		{"query replies split", []string{"\x1b]11;rgb:0000", "/0000\x07\x1b", "[?62;22c"}, 0},
		{"lone escape then text", []string{"\x1b", "ab"}, 2},
		{"kitty keys", []string{"\x1b[97u\x1b[98;2u", "\x1b[99;5u"}, 0},
		{"kitty enter", []string{"a\x1b[13u"}, 0},
		{"modify other keys", []string{"\x1b[27;2;65~", "\x1b[27;5;117~"}, 0},
		{"rune split over writes", []string{"\xc3", "\xa9"}, 1},
	} {
		d := &draft{}
		for _, w := range c.writes {
			d.feed([]byte(w))
		}
		if d.count != c.count {
			t.Errorf("%s: count = %d, want %d", c.name, d.count, c.count)
		}
	}
}
