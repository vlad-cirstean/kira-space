package wirerecord

import (
	"encoding/json"
	"path/filepath"
	"reflect"
	"slices"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/in"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/door/out"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/reporoot"
)

const (
	doorsFile = "doors.json"
	// sampleSecret is the only value a door.Secret is ever recorded with.
	sampleSecret = "sample-secret"
)

var secretType = reflect.TypeFor[door.Secret]()

// doorValue is one recorded message of a door and its Go type.
type doorValue struct {
	key key
	typ reflect.Type
}

func doorRows() []door.Row { return slices.Concat(out.Rows(), in.Rows()) }

func doorNames() []string {
	var names []string
	for _, r := range doorRows() {
		names = append(names, r.Name)
	}
	return names
}

// doorValues lists the door messages that carry data; a notice's argument is its payload.
func doorValues() []doorValue {
	var values []doorValue
	add := func(name, dir string, t reflect.Type) {
		if carries(t) {
			values = append(values, doorValue{key{doorsFile, name, dir}, t})
		}
	}
	for _, r := range doorRows() {
		if r.Result == nil {
			add(r.Name, dirPayload, r.Args)
			continue
		}
		add(r.Name, dirArgs, r.Args)
		add(r.Name, dirResult, r.Result)
	}
	return values
}

// sample is a value of t with every field set, one element in each list and map.
func sample(t reflect.Type) any {
	v := reflect.New(t).Elem()
	fill(v, "sample")
	return v.Interface()
}

func fill(v reflect.Value, name string) {
	switch v.Type() {
	case secretType:
		v.SetString(sampleSecret)
		return
	case reflect.TypeFor[door.AuthOutcome]():
		v.SetString(string(door.AuthGranted))
		return
	case reflect.TypeFor[json.RawMessage]():
		v.SetBytes([]byte(`{"sample":true}`))
		return
	}
	switch v.Kind() {
	case reflect.String:
		v.SetString(name)
	case reflect.Bool:
		v.SetBool(true)
	case reflect.Int, reflect.Int64:
		v.SetInt(1)
	case reflect.Uint64:
		v.SetUint(1)
	case reflect.Struct:
		for i := range v.NumField() {
			fill(v.Field(i), v.Type().Field(i).Name)
		}
	case reflect.Pointer:
		v.Set(reflect.New(v.Type().Elem()))
		fill(v.Elem(), name)
	case reflect.Slice:
		v.Set(reflect.MakeSlice(v.Type(), 1, 1))
		fill(v.Index(0), name)
	case reflect.Map:
		elem := reflect.New(v.Type().Elem()).Elem()
		fill(elem, name)
		v.Set(reflect.MakeMap(v.Type()))
		v.SetMapIndex(reflect.ValueOf("sample").Convert(v.Type().Key()), elem)
	default:
		panic("wirerecord: no sample for " + v.Type().String())
	}
}

// secretsIn are the door.Secret values below v.
func secretsIn(v reflect.Value) []string {
	var found []string
	if v.Type() == secretType {
		return []string{v.String()}
	}
	switch v.Kind() {
	case reflect.Struct:
		for _, f := range v.Fields() {
			found = append(found, secretsIn(f)...)
		}
	case reflect.Pointer:
		if !v.IsNil() {
			found = secretsIn(v.Elem())
		}
	case reflect.Slice, reflect.Array:
		for i := range v.Len() {
			found = append(found, secretsIn(v.Index(i))...)
		}
	case reflect.Map:
		for _, e := range v.Seq2() {
			found = append(found, secretsIn(e)...)
		}
	}
	return found
}

func TestRecordedDoorSecretsAreTheSampleWord(t *testing.T) {
	recorded := readFile(t, filepath.Join(reporoot.Dir(t), recordedDir, doorsFile))
	seen := 0
	for _, d := range doorValues() {
		data, err := json.Marshal(recorded[d.key.name][d.key.dir])
		if err != nil {
			t.Fatal(err)
		}
		v := reflect.New(d.typ)
		if err := json.Unmarshal(data, v.Interface()); err != nil {
			t.Fatalf("%s %s: %v", d.key.name, d.key.dir, err)
		}
		for _, s := range secretsIn(v.Elem()) {
			seen++
			if s != sampleSecret {
				t.Errorf("%s %s records a secret other than %q", d.key.name, d.key.dir, sampleSecret)
			}
		}
	}
	if seen == 0 {
		t.Error("no recorded door value holds a secret, so the check saw none")
	}
}
