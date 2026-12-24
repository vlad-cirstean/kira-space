package main

import (
	"os"
	"path/filepath"
	"regexp"
	"strings"
	"testing"

	"github.com/wailsapp/wails/v3/pkg/application"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/channeltypes"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

const root = "../../../.."

var hashLine = regexp.MustCompile(`SCHEMA_HASH: &str = "[0-9a-f]+"`)

// The LayoutService, host call and channel modules were written and reviewed by hand before the
// generator; it must give them back byte for byte.
func TestReproducesHandWrittenModules(t *testing.T) {
	in, err := appInput(root)
	if err != nil {
		t.Fatal(err)
	}
	in.services = []application.Service{application.NewService(&bridge.LayoutService{})}
	in.channels = nil
	for _, r := range channeltypes.Rows {
		if r.Name == bridge.ChannelLayoutChanged {
			in.channels = []channeltypes.Row{r}
		}
	}
	in.hostCalls, in.streams, in.exprs = hostcall.Methods, nil, nil
	out, err := generate(in)
	if err != nil {
		t.Fatal(err)
	}
	got, err := files(root, out, "0")
	if err != nil {
		t.Fatal(err)
	}
	entries, err := os.ReadDir("testdata/handwritten")
	if err != nil {
		t.Fatal(err)
	}
	for _, e := range entries {
		want, err := os.ReadFile(filepath.Join("testdata/handwritten", e.Name()))
		if err != nil {
			t.Fatal(err)
		}
		have := got[generatedDir+"/"+e.Name()]
		if a, b := hashLine.ReplaceAllString(have, ""), hashLine.ReplaceAllString(string(want), ""); a != b {
			t.Errorf("%s differs:\n%s", e.Name(), a)
		}
	}
	// Every other module the run made must be listed above.
	if n := len(got) - 2; n != len(entries) {
		t.Errorf("generated %d modules, %d are hand-written", n, len(entries))
	}
}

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
