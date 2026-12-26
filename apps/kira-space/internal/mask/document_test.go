package mask

import "testing"

func TestSetDocument(t *testing.T) {
	set := Set{Rules: map[string]Rule{
		"email":     {Kind: KindRedact},
		"user.name": {Kind: KindRedact},
		"tags":      {Kind: KindRedact},
		"ssn":       {Kind: KindEmail},
		"a.ssn":     {Kind: KindRedact},
	}}
	const redacted = `"[redacted]"`
	cases := []struct{ name, in, want string }{
		{"plain name at any depth and case",
			`{"EMAIL":"a@b.c","x":[{"y":{"Email":"d@e.f"}}]}`,
			`{"EMAIL":` + redacted + `,"x":[{"y":{"Email":` + redacted + `}}]}`},
		{"dotted path from the root, indexes ignored",
			`{"user":[{"name":"n"}],"other":{"user":{"name":"kept"}},"name":"kept"}`,
			`{"user":[{"name":` + redacted + `}],"other":{"user":{"name":"kept"}},"name":"kept"}`},
		{"dotted key splits, and below a masked path",
			`{"user.name":"n","user.name.first":"f"}`,
			`{"user.name":` + redacted + `,"user.name.first":` + redacted + `}`},
		{"scalar array per element, null stays",
			`{"tags":["a",null,{"$numberInt":"4"}],"email":null}`,
			`{"tags":[` + redacted + `,null,` + redacted + `],"email":null}`},
		{"object and nested array redacted whole",
			`{"email":{"work":"w"},"tags":[["a"]]}`,
			`{"email":` + redacted + `,"tags":` + redacted + `}`},
		{"repeated keys both masked, other wrappers untouched",
			`{"email":"a","email":"b","n":{"$numberLong":"5"},"at":{"$date":{"$numberLong":"0"}}}`,
			`{"email":` + redacted + `,"email":` + redacted + `,"n":{"$numberLong":"5"},"at":{"$date":{"$numberLong":"0"}}}`},
		{"special types redacted",
			`{"ssn":{"$binary":{"base64":"AAAA","subType":"00"}}}`,
			`{"ssn":` + redacted + `}`},
		{"strictest rule wins", `{"a":{"ssn":"x@y.z"}}`, `{"a":{"ssn":` + redacted + `}}`},
		{"code scope is walked",
			`{"f":{"$code":"c","$scope":{"email":"a"}}}`,
			`{"f":{"$code":"c","$scope":{"email":` + redacted + `}}}`},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			got, err := set.Document(tc.in)
			if err != nil {
				t.Fatal(err)
			}
			if got != tc.want {
				t.Errorf("got  %s\nwant %s", got, tc.want)
			}
		})
	}

	for _, cut := range []string{`{"email":"a`, `{"email":"a"}tail`, `"email"`, ``} {
		if out, err := set.Document(cut); err == nil || out != "" {
			t.Errorf("Document(%q) = %q, %v; want a refusal with no text", cut, out, err)
		}
	}
}

func TestSetDocumentID(t *testing.T) {
	set := Set{Rules: map[string]Rule{"_id": {Kind: KindRedact}, "email": {Kind: KindRedact}}}
	for in, want := range map[string]string{
		"":                                    "",
		`{"$oid":"0123456789abcdef01234567"}`: `"[redacted]"`,
		`{"email":"a"}`:                       `"[redacted]"`,
	} {
		got, err := set.DocumentID(in)
		if err != nil || got != want {
			t.Errorf("DocumentID(%s) = %s, %v; want %s", in, got, err, want)
		}
	}
	nested := Set{Rules: map[string]Rule{"_id.email": {Kind: KindRedact}}}
	if got, err := nested.DocumentID(`{"email":"a","n":"b"}`); err != nil || got != `{"email":"[redacted]","n":"b"}` {
		t.Errorf("DocumentID = %s, %v", got, err)
	}
}

func TestPathUse(t *testing.T) {
	s := Set{Rules: map[string]Rule{"ssn": {}, "user.email": {}}}
	cases := []struct {
		path          string
		masked, below bool
	}{
		{"name", false, false},
		{"SSN", true, false},
		{"a.ssn", true, false},
		{"ssn.last", false, true},
		{"user.email", true, false},
		{"user.0.email", true, false},
		{"user.email.domain", false, true},
		{"email", false, false},
		{"ssn.0", true, true},
	}
	for _, c := range cases {
		if masked, below := s.PathUse(c.path); masked != c.masked || below != c.below {
			t.Errorf("PathUse(%q) = %v, %v; want %v, %v", c.path, masked, below, c.masked, c.below)
		}
	}
	if !s.Holds("user") || s.Holds("_id") {
		t.Error("Holds: a dotted rule reaches into user, none into _id")
	}
}
