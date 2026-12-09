package environments

import (
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

func plain(name, value string) model.Variable { return model.Variable{Name: name, Value: value} }

func secret(name, ref string, set bool) model.Variable {
	return model.Variable{Name: name, IsSecret: true, SecretSet: set, SecretRef: ref}
}

func TestEffective(t *testing.T) {
	env := func(rows ...model.Variable) Layer {
		return Layer{Source: SourceEnvironment, Namespace: SecretOwner, Rows: rows}
	}
	col := func(rows ...model.Variable) Layer {
		return Layer{Source: SourceCollection, Namespace: CollectionSecretOwner, Rows: rows}
	}
	type want struct {
		name, value, source string
		secret              bool
		ref                 secretRef
	}
	cases := []struct {
		name   string
		layers []Layer
		want   []want
	}{
		{
			name:   "collection only",
			layers: []Layer{col(plain("a", "1"))},
			want:   []want{{name: "a", value: "1", source: SourceCollection}},
		},
		{
			name:   "environment wins over collection",
			layers: []Layer{env(plain("a", "env")), col(plain("a", "col"), plain("b", "2"))},
			want:   []want{{name: "a", value: "env", source: SourceEnvironment}, {name: "b", value: "2", source: SourceCollection}},
		},
		{
			name:   "first duplicate inside a layer wins",
			layers: []Layer{env(plain("a", "first"), plain("a", "second"))},
			want:   []want{{name: "a", value: "first", source: SourceEnvironment}},
		},
		{
			name:   "unset environment secret shadows a collection value",
			layers: []Layer{env(secret("t", "env.t", false)), col(plain("t", "leak"))},
			want:   []want{{name: "t", source: SourceEnvironment, secret: true, ref: secretRef{SecretOwner, "env.t"}}},
		},
		{
			name:   "collection secret shadows nothing above it",
			layers: []Layer{env(plain("t", "env")), col(secret("t", "col.t", true))},
			want:   []want{{name: "t", value: "env", source: SourceEnvironment}},
		},
		{
			name:   "environment plain value shadows a collection secret",
			layers: []Layer{env(plain("t", "env")), col(secret("t", "col.t", true), plain("u", "x"))},
			want:   []want{{name: "t", value: "env", source: SourceEnvironment}, {name: "u", value: "x", source: SourceCollection}},
		},
		{
			name:   "secret refs keep their namespace",
			layers: []Layer{env(secret("a", "s", true)), col(secret("b", "s", true))},
			want: []want{
				{name: "a", source: SourceEnvironment, secret: true, ref: secretRef{SecretOwner, "s"}},
				{name: "b", source: SourceCollection, secret: true, ref: secretRef{CollectionSecretOwner, "s"}},
			},
		},
		{name: "no layers", layers: nil, want: nil},
	}
	for _, tc := range cases {
		t.Run(tc.name, func(t *testing.T) {
			got := Effective(tc.layers...)
			if len(got) != len(tc.want) {
				t.Fatalf("got %d variables %+v, want %d", len(got), got, len(tc.want))
			}
			for i, w := range tc.want {
				g := got[i]
				if g.Name != w.name || g.Value != w.value || g.Source != w.source || g.IsSecret != w.secret || g.ref != w.ref {
					t.Errorf("variable %d = %+v, want %+v", i, g, w)
				}
			}
		})
	}
}

func TestBindingEnvironmentID(t *testing.T) {
	cases := []struct {
		raw, active, want string
		bad               bool
	}{
		{"", "e1", "", false},
		{"off", "e1", "", false},
		{"active", "e1", "e1", false},
		{"active", "", "", false},
		{"staging", "e1", "staging", false},
		{"Not Valid", "e1", "", true},
	}
	for _, tc := range cases {
		b, err := ParseBinding(tc.raw)
		if tc.bad {
			if err == nil {
				t.Errorf("ParseBinding(%q) accepted", tc.raw)
			}
			continue
		}
		if err != nil {
			t.Fatalf("ParseBinding(%q): %v", tc.raw, err)
		}
		if got := b.EnvironmentID(tc.active); got != tc.want {
			t.Errorf("binding %q active %q = %q, want %q", tc.raw, tc.active, got, tc.want)
		}
	}
}

func TestExportable(t *testing.T) {
	for name, want := range map[string]bool{
		"base_url": true, "_x1": true, "Token": true,
		"1abc": false, "with-dash": false, "with space": false, "": false,
		"KIRA_TASK": false, "KIRA_PARAM_X": false, "kira_lower": true,
	} {
		if got := exportable(name); got != want {
			t.Errorf("exportable(%q) = %v, want %v", name, got, want)
		}
	}
}
