package api_test

import (
	"bytes"
	"encoding/json"
	"path/filepath"
	"reflect"
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/appwire"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wiretypes/api"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/reporoot"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/testseam"
	"github.com/kirathecat/kira-studio/internal/boundmethods"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/jsonx"
	"github.com/kirathecat/kira-studio/internal/sidecar/hostcall"
)

// TestParity holds the typed services to the bound ones, both ways: the same services under the
// wired struct's names, the same methods, the same argument count. Service Test, which only a test
// build binds, is held to its table instead.
func TestParity(t *testing.T) {
	bound := map[string]int{}
	for _, m := range boundmethods.Of((&appwire.Wired{}).Bound()) {
		n := len(m.Params)
		if m.Context {
			n++
		}
		bound[m.FullName()] = n
	}
	for _, m := range testseam.Calls {
		n := 1 // ctx
		if _, none := m.Args.(hostcall.Empty); !none {
			n++
		}
		bound[m.Name] = n
	}
	typed := map[string]int{}
	services := reflect.ValueOf(api.New(nil)).Elem()
	wired := reflect.TypeFor[appwire.Wired]()
	for i := range services.NumField() {
		field := services.Type().Field(i)
		of, ok := wired.FieldByName(field.Name)
		if field.Name != testseam.Service && (!ok || of.Type.Elem().Name() != field.Type.Elem().Name()) {
			t.Errorf("api.Services.%s is no field of the same service in appwire.Wired", field.Name)
		}
		for j := range field.Type.NumMethod() {
			m := field.Type.Method(j)
			// In(0) is the receiver.
			typed[field.Type.Elem().Name()+"."+m.Name] = m.Type.NumIn() - 1
		}
	}
	for name, n := range bound {
		if got, ok := typed[name]; !ok || got != n {
			t.Errorf("%s takes %d arguments, typed: %d, present %t", name, n, got, ok)
		}
	}
	for name := range typed {
		if _, ok := bound[name]; !ok {
			t.Errorf("%s is typed but not bound", name)
		}
	}
}

func decoded(t *testing.T, raw []byte) any {
	t.Helper()
	dec := json.NewDecoder(bytes.NewReader(raw))
	dec.UseNumber()
	var v any
	if err := dec.Decode(&v); err != nil {
		t.Fatal(err)
	}
	return v
}

// zero reports a value an omitted field reads as.
func zero(v any) bool {
	switch x := v.(type) {
	case nil:
		return true
	case bool:
		return !x
	case string:
		return x == ""
	case json.Number:
		return x.String() == "0"
	case []any:
		return len(x) == 0
	case map[string]any:
		return len(x) == 0
	}
	return false
}

// same compares two decoded values. What the app sends may leave out a field at its zero value,
// which the copy, as the original, then writes.
func same(stored, encoded any, sent bool) bool {
	switch s := stored.(type) {
	case map[string]any:
		e, ok := encoded.(map[string]any)
		if !ok {
			return false
		}
		for key, v := range s {
			if got, ok := e[key]; !ok && !(sent && zero(v)) || ok && !same(v, got, sent) {
				return false
			}
		}
		for key, v := range e {
			if _, ok := s[key]; !ok && !(sent && zero(v)) {
				return false
			}
		}
		return true
	case []any:
		e, ok := encoded.([]any)
		return ok && slices.EqualFunc(s, e, func(a, b any) bool { return same(a, b, sent) })
	}
	return stored == encoded
}

// The recorder writes this for every time, which only a string field could decode.
var recordedTime, someTime = []byte(`"<time>"`), []byte(`"2000-01-02T03:04:05Z"`)

func roundTrip(t *testing.T, name string, raw json.RawMessage, into any, sent bool) {
	t.Helper()
	raw = bytes.ReplaceAll(raw, recordedTime, someTime)
	if err := jsonx.Strict(raw, into); err != nil {
		t.Errorf("%s: decode: %v", name, err)
		return
	}
	got, err := json.Marshal(into)
	if err != nil {
		t.Errorf("%s: encode: %v", name, err)
		return
	}
	if !same(decoded(t, raw), decoded(t, got), sent) {
		t.Errorf("%s: stored %s, encoded %s", name, raw, got)
	}
}

// TestRecordedValuesRoundTrip decodes every recorded wire value strictly into its copy.
func TestRecordedValuesRoundTrip(t *testing.T) {
	dir := filepath.Join(reporoot.Dir(t), "apps/kira-space-gpui/crates/kira-wire/testdata/recorded")
	files := map[string]map[string]map[string]json.RawMessage{}
	var names []string
	for _, row := range recordedRows {
		if files[row.file] != nil {
			continue
		}
		raw, err := fileservice.Host().ReadFile(filepath.Join(dir, row.file))
		if err != nil {
			t.Fatal(err)
		}
		var values map[string]map[string]json.RawMessage
		if err := json.Unmarshal(raw, &values); err != nil {
			t.Fatalf("%s: %v", row.file, err)
		}
		files[row.file], names = values, append(names, row.file)
	}
	for _, row := range recordedRows {
		name := row.name + " " + row.dir
		raw, ok := files[row.file][row.name][row.dir]
		if !ok {
			t.Errorf("%s: no recorded value in %s", name, row.file)
			continue
		}
		delete(files[row.file][row.name], row.dir)
		sent := row.dir == "args" && row.file != "host.json" || row.dir == "toGo"
		if !row.tuple {
			roundTrip(t, name, raw, row.values[0], sent)
			continue
		}
		var args []json.RawMessage
		if err := json.Unmarshal(raw, &args); err != nil || len(args) != len(row.values) {
			t.Errorf("%s: %s is not an array of %d arguments", name, raw, len(row.values))
			continue
		}
		for i, a := range args {
			roundTrip(t, name, a, row.values[i], sent)
		}
	}
	slices.Sort(names)
	for _, file := range names {
		for name, directions := range files[file] {
			for direction := range directions {
				t.Errorf("%s %s: recorded in %s, but no such message", name, direction, file)
			}
		}
	}
}
