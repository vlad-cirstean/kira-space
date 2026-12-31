package wireapp_test

import (
	"bytes"
	"encoding/json"
	"os"
	"reflect"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/flowharness/wireapp/testopts"
)

// The Rust program reads its own copy of the options document. Its sample sets every field, so
// this and the Rust test that reads it keep the two copies from drifting.
func TestOptionsSampleMatchesTheDocument(t *testing.T) {
	raw, err := os.ReadFile("../../../../kira-space-gpui/crates/kira-headless/testdata/options.json")
	if err != nil {
		t.Fatal(err)
	}
	var doc testopts.Document
	strict := json.NewDecoder(bytes.NewReader(raw))
	strict.DisallowUnknownFields()
	if err := strict.Decode(&doc); err != nil {
		t.Fatal(err)
	}
	everyFieldSet(t, "document", reflect.ValueOf(doc))
	written, err := json.Marshal(doc)
	if err != nil {
		t.Fatal(err)
	}
	var sample, back any
	if err := json.Unmarshal(raw, &sample); err != nil {
		t.Fatal(err)
	}
	if err := json.Unmarshal(written, &back); err != nil {
		t.Fatal(err)
	}
	if !reflect.DeepEqual(sample, back) {
		t.Errorf("written back as %s", written)
	}
}

// everyFieldSet fails for a field of testopts the sample leaves at its zero value.
func everyFieldSet(t *testing.T, path string, v reflect.Value) {
	t.Helper()
	if v.IsZero() {
		t.Errorf("the sample does not set %s", path)
		return
	}
	if v.Kind() == reflect.Pointer {
		v = v.Elem()
	}
	if v.Kind() != reflect.Struct || v.Type().PkgPath() != reflect.TypeFor[testopts.Document]().PkgPath() {
		return
	}
	for i := range v.NumField() {
		everyFieldSet(t, path+"."+v.Type().Field(i).Name, v.Field(i))
	}
}
