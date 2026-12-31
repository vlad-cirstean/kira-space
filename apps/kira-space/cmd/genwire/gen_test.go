package main

import (
	"maps"
	"strings"
	"testing"
)

func sample(t *testing.T, pkg string) (*universe, *rtype, error) {
	t.Helper()
	pkgs, err := load(".", []string{"./testdata/" + pkg})
	if err != nil {
		t.Fatal(err)
	}
	u := newUniverse(pkgs, nil)
	row, err := u.lookup(pkgs[0].PkgPath, "Row")
	if err != nil {
		t.Fatal(err)
	}
	r, err := u.rust(row, "Row")
	return u, r, err
}

func TestTypeTable(t *testing.T) {
	u, row, err := sample(t, "sample")
	if err != nil {
		t.Fatal(err)
	}
	// Row is sent by Go, Draft only by the UI.
	markSent(row)
	for path, pkg := range u.pkgs {
		if strings.HasSuffix(path, "testdata/sample") {
			draft := pkg.Scope().Lookup("Draft").Type()
			if _, err := u.rust(draft, "Draft"); err != nil {
				t.Fatal(err)
			}
		}
	}
	u.boxRecursive()
	m := newModule("sample")
	for _, d := range ordered(u.sorted()) {
		m.decl(d)
	}
	src := m.source()
	for _, want := range []string{
		"pub shared: String,",
		`deserialize_with = "crate::required")]` + "\n    pub pointer: Option<Inner>,",
		"#[serde(default)]\n    pub deep: String,",
		"#[serde(default)]\npub struct Draft {",
		"pub nullable: Option<Vec<i64>>,",
		`#[serde(default, skip_serializing_if = "Option::is_none")]` + "\n    pub optional: Option<String>,",
		`deserialize_with = "crate::null_default"` + ")]\n    pub slice: Vec<i64>,",
		`skip_serializing_if = "BTreeMap::is_empty")]` + "\n    pub map: BTreeMap<String, i64>,",
		`deserialize_with = "crate::null_entries"` + ")]\n    pub lists: BTreeMap<String, Vec<i64>>,",
		`skip_serializing_if = "std::ops::Not::not")]` + "\n    pub flag: bool,",
		"pub count: i64,",
		"pub size: u64,",
		"pub level: Level,",
		"pub plain: String,",
		"pub state: State,",
		"pub at: String,",
		"pub free: Json,",
		"pub raw: Json,",
		"pub bytes: String,",
		"pub r#type: String,",
		"pub anon: RowAnon,",
		"pub nothing: Empty,",
		"pub next: Option<Box<Node>>,",
		`pub const HIGH_ISH: Self = Self(Cow::Borrowed("high-ish"));`,
		"pub struct State(pub i64);",
		"pub const BUSY: Self = Self(1);",
	} {
		if !strings.Contains(src, want) {
			t.Errorf("missing %q in\n%s", want, src)
		}
	}
	for _, absent := range []string{"hidden", "private"} {
		if strings.Contains(src, absent) {
			t.Errorf("%q must not be generated", absent)
		}
	}
}

func TestUnsupportedTypeNamesItsPath(t *testing.T) {
	_, _, err := sample(t, "unsupported")
	if err == nil || !strings.Contains(err.Error(), "Row.Items[].Done") {
		t.Fatalf("got %v, want an error naming Row.Items[].Done", err)
	}
}

// The test seam types reach the Go copy only: a release build's schema must not move with them.
func TestTestSeamStaysOutOfTheSchema(t *testing.T) {
	root, err := repoRoot()
	if err != nil {
		t.Fatal(err)
	}
	in, err := appInput(root)
	if err != nil {
		t.Fatal(err)
	}
	with, err := generate(in)
	if err != nil {
		t.Fatal(err)
	}
	in.testCalls, in.testAsks = nil, nil
	without, err := generate(in)
	if err != nil {
		t.Fatal(err)
	}
	if got, want := schemaHash(with), schemaHash(without); got != want {
		t.Errorf("schema hash with the test seam %s, without %s", got, want)
	}
	if !maps.Equal(with.modules, without.modules) || with.registry != without.registry {
		t.Error("the test seam changes the Rust output")
	}
}
