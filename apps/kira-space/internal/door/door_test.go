package door_test

import (
	"bytes"
	"fmt"
	"go/ast"
	"go/parser"
	"go/token"
	"log/slog"
	"os"
	"path/filepath"
	"reflect"
	"slices"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/bridge/channeltypes"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/in"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
)

// declared are the interface types a package's source declares.
func declared(t *testing.T, dir string) []string {
	t.Helper()
	files, err := filepath.Glob(dir + "/*.go")
	if err != nil {
		t.Fatal(err)
	}
	var names []string
	for _, path := range files {
		f, err := parser.ParseFile(token.NewFileSet(), path, nil, 0)
		if err != nil {
			t.Fatal(err)
		}
		ast.Inspect(f, func(n ast.Node) bool {
			if s, ok := n.(*ast.TypeSpec); ok {
				if _, ok := s.Type.(*ast.InterfaceType); ok {
					names = append(names, s.Name.Name)
				}
			}
			return true
		})
	}
	slices.Sort(names)
	return names
}

// Rows panics on a method of another shape.
func TestEveryGroupIsListed(t *testing.T) {
	for dir, groups := range map[string][]reflect.Type{"in": in.Groups, "out": out.Groups} {
		var listed []string
		for _, g := range groups {
			listed = append(listed, g.Name())
		}
		slices.Sort(listed)
		if want := declared(t, dir); !slices.Equal(listed, want) {
			t.Errorf("%s.Groups lists %v, the package declares %v", dir, listed, want)
		}
		door.Rows(groups...)
	}
}

func TestCallList(t *testing.T) {
	var got []string
	for _, r := range append(out.Rows(), in.Rows()...) {
		got = append(got, r.Name)
	}
	got = append(got, out.Channels...)
	slices.Sort(got)
	if d := slices.Compact(slices.Clone(got)); len(d) != len(got) {
		t.Errorf("a name is listed twice: %v", got)
	}
	data, err := os.ReadFile("testdata/calls.txt")
	if err != nil {
		t.Fatal(err)
	}
	want := strings.Fields(string(data))
	if !slices.Equal(got, want) {
		t.Errorf("testdata/calls.txt differs from the doors. Removing a line is fine, adding one needs a "+
			"change in SPEC.md.\ngot:\n%s", strings.Join(got, "\n"))
	}
}

func TestChannelsHaveRows(t *testing.T) {
	rows := map[string]bool{}
	for _, r := range channeltypes.Rows {
		rows[r.Name] = true
	}
	for _, c := range out.Channels {
		if !rows[c] {
			t.Errorf("channel %s has no row in channeltypes", c)
		}
	}
}

func TestSecretIsNeverPrinted(t *testing.T) {
	const value = "s3cr3t-value"
	s := door.Secret(value)
	messages := []any{
		s,
		&s,
		door.LifeStart{Key: s},
		door.Grant{Headers: map[string]door.Secret{"Authorization": s}},
		door.RunEnv{Vars: []door.RunEnvVar{{Value: s}}},
		door.UserEnv{Vars: []door.Secret{s}},
	}
	var log bytes.Buffer
	text := slog.New(slog.NewTextHandler(&log, nil))
	asJSON := slog.New(slog.NewJSONHandler(&log, nil))
	for _, m := range messages {
		for _, verb := range []string{"%v", "%+v", "%#v", "%s", "%q", "%x"} {
			fmt.Fprintf(&log, verb+"\n", m)
		}
		text.Info("message", "m", m)
		asJSON.Info("message", "m", m)
	}
	if out := log.String(); strings.Contains(out, value) || strings.Contains(out, fmt.Sprintf("%x", value)) {
		t.Errorf("a secret value was printed:\n%s", out)
	}
}
