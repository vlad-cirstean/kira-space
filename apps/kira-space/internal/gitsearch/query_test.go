package gitsearch

import "testing"

func mustMatch(t *testing.T, m *Matcher, s string) bool {
	t.Helper()
	ok, err := m.matchText(s)
	if err != nil {
		t.Fatalf("matchText(%q): %v", s, err)
	}
	return ok
}

func TestCompile_EmptyTextMatchesNothing(t *testing.T) {
	t.Parallel()
	m, err := Compile(Query{Text: ""})
	if err != nil {
		t.Fatalf("Compile: %v", err)
	}
	got, _ := m.MatchFields(CommitFields{Subject: "anything at all", Body: "anything"})
	if len(got) != 0 {
		t.Fatalf("MatchFields on an empty-text matcher = %v, want none", got)
	}
}

func TestCompile_LiteralMode(t *testing.T) {
	t.Parallel()
	m, err := Compile(Query{Text: "widget"})
	if err != nil {
		t.Fatalf("Compile: %v", err)
	}
	if !mustMatch(t, m, "the widget cache") {
		t.Fatal("expected a literal-mode match")
	}
	// A literal-mode pattern's metacharacters must be escaped, not interpreted -- "wid.et" as a
	// literal needle must not match "widget" via a wildcard '.'.
	m2, err := Compile(Query{Text: "wid.et"})
	if err != nil {
		t.Fatalf("Compile: %v", err)
	}
	if mustMatch(t, m2, "widget") {
		t.Fatal("literal mode must escape regex metacharacters")
	}
	if !mustMatch(t, m2, "wid.et") {
		t.Fatal("literal mode must still match the literal text with its literal dot")
	}
}

func TestCompile_RegexMode(t *testing.T) {
	t.Parallel()
	m, err := Compile(Query{Text: "wid(get|ening)", Regex: true})
	if err != nil {
		t.Fatalf("Compile: %v", err)
	}
	if !mustMatch(t, m, "Fix the widget cache") {
		t.Fatal("expected a regex-mode alternation match")
	}
}

// TestCompile_ECMAScriptDialect pins the regexp2 option flags (ECMAScript, no Unicode), not the library.
func TestCompile_ECMAScriptDialect(t *testing.T) {
	t.Parallel()
	cases := []struct {
		name string
		q    Query
		text string
		want bool
	}{
		{"lookahead", Query{Text: "needle(?= in)", Regex: true}, "needle in haystack", true},
		{"lookbehind", Query{Text: "(?<=Zed )Zebra", Regex: true}, "Zed Zebra", true},
		{"backreference", Query{Text: `\b(\w+) \1\b`, Regex: true}, "so again again now", true},
		{"dot excludes newline", Query{Text: "a.b", Regex: true}, "a\nb", false},
		{"whitespace class has NBSP", Query{Text: `a\sb`, Regex: true}, "a\u00a0b", true},
		{"p escape is identity", Query{Text: `\p{L}`, Regex: true}, "p{L}", true},
		{"legacy fold: k vs Kelvin", Query{Text: "k", Regex: true}, "\u212a", false},
		{"whole-word non-word edge", Query{Text: "#123", WholeWord: true}, "fix (#123)", true},
		{"whole-word inside word", Query{Text: "widget", WholeWord: true}, "subwidgetary", false},
		{"whole-word alternation", Query{Text: "foo|foobar", Regex: true, WholeWord: true}, "foobar", true},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			t.Parallel()
			m, err := Compile(tc.q)
			if err != nil {
				t.Fatalf("Compile: %v", err)
			}
			if got := mustMatch(t, m, tc.text); got != tc.want {
				t.Fatalf("match(%q) = %v, want %v", tc.text, got, tc.want)
			}
		})
	}
}

func TestCompile_ShaPrefix(t *testing.T) {
	t.Parallel()
	m, err := Compile(Query{Text: "218224"})
	if err != nil {
		t.Fatalf("Compile: %v", err)
	}
	if m.shaPrefix != "218224" {
		t.Fatalf("shaPrefix = %q, want %q", m.shaPrefix, "218224")
	}

	m2, err := Compile(Query{Text: "218"})
	if err != nil {
		t.Fatalf("Compile: %v", err)
	}
	if m2.shaPrefix != "" {
		t.Fatalf("shaPrefix = %q, want empty (below MinShaPrefix)", m2.shaPrefix)
	}

	// A sha-prefix arm exists regardless of regex/literal mode -- it is tested separately in
	// compileQuery/Compile, over the raw text, not the compiled pattern.
	m3, err := Compile(Query{Text: "ABCD", Regex: true})
	if err != nil {
		t.Fatalf("Compile: %v", err)
	}
	if m3.shaPrefix != "abcd" {
		t.Fatalf("shaPrefix = %q, want lower-cased %q", m3.shaPrefix, "abcd")
	}
}

func TestCompile_RegexCaseSensitivity(t *testing.T) {
	t.Parallel()
	sensitive, err := Compile(Query{Text: "WIDGET", Regex: true, CaseSensitive: true})
	if err != nil {
		t.Fatalf("Compile: %v", err)
	}
	if mustMatch(t, sensitive, "widget") {
		t.Fatal("case-sensitive regex mode must not fold case")
	}

	insensitive, err := Compile(Query{Text: "WIDGET", Regex: true})
	if err != nil {
		t.Fatalf("Compile: %v", err)
	}
	if !mustMatch(t, insensitive, "widget") {
		t.Fatal("case-insensitive regex mode must fold case")
	}
}

func TestIsHexPrefixText(t *testing.T) {
	t.Parallel()
	cases := []struct {
		text string
		want bool
	}{
		{"abcd", true},
		{"ABCD", true},
		{"abc", false},                    // below MinShaPrefix
		{"g123", false},                   // not hex
		{string(make([]byte, 41)), false}, // above maxShaPrefix (zero bytes are not hex either, but length alone should already fail)
	}
	for _, tc := range cases {
		if got := isHexPrefixText(tc.text); got != tc.want {
			t.Fatalf("isHexPrefixText(%q) = %v, want %v", tc.text, got, tc.want)
		}
	}
}
