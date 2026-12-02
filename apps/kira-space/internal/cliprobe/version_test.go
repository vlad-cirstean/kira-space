package cliprobe

import "testing"

func TestParseVersionLine(t *testing.T) {
	cases := []struct {
		in, name string
		want     string
		wantOk   bool
	}{
		{"git version 2.42.0\n", "git", "2.42.0", true},
		{"git version 2.42.0 (Apple Git-135)\n", "git", "2.42.0", true},
		{"gh version 2.42.0 (2024-01-08)\n", "gh", "2.42.0", true},
		{"gh version 2.42.0\n", "git", "", false},
		{"not git output at all\n", "git", "", false},
		{"", "git", "", false},
	}
	for _, c := range cases {
		got, ok := ParseVersionLine(c.in, c.name)
		if got != c.want || ok != c.wantOk {
			t.Errorf("ParseVersionLine(%q, %q) = (%q, %v), want (%q, %v)", c.in, c.name, got, ok, c.want, c.wantOk)
		}
	}
}

func TestVersionLess(t *testing.T) {
	cases := []struct {
		a, b string
		want bool
	}{
		{"2.37.9", "2.38.0", true},
		{"2.38.0", "2.38.0", false},
		{"2.39.0", "2.38.0", false},
		{"2.38.0.windows.1", "2.38.0", false},
		{"1.9.9", "2.38.0", true},
	}
	for _, c := range cases {
		if got := VersionLess(c.a, c.b); got != c.want {
			t.Errorf("VersionLess(%q, %q) = %v, want %v", c.a, c.b, got, c.want)
		}
	}
}
