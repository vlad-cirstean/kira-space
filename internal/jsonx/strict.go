package jsonx

import (
	"bytes"
	"encoding/json"
	"errors"
	"fmt"
	"io"
	"reflect"
	"strings"
	"sync"
)

// KeyChecker is a type with its own UnmarshalJSON that has fixed keys: DisallowUnknownFields stops
// there, so Strict asks it. A type with an UnmarshalJSON and no CheckKeys stays open, as
// agentcfg.Settings does on purpose: its unknown keys are sections.
type KeyChecker interface {
	CheckKeys(data json.RawMessage) error
}

var (
	keyCheckerType  = reflect.TypeFor[KeyChecker]()
	unmarshalerType = reflect.TypeFor[json.Unmarshaler]()
	// holds caches, per type, whether a KeyChecker is reachable from it.
	holds sync.Map
)

// Reason is what a decode error may be reported as: it names the field and never a value, since a
// request can hold secrets.
func Reason(err error) string {
	if msg := err.Error(); strings.HasPrefix(msg, "json: unknown field ") {
		return msg
	}
	var typed *json.UnmarshalTypeError
	if errors.As(err, &typed) && typed.Field != "" {
		return fmt.Sprintf("wrong type for field %q", typed.Field)
	}
	return "invalid value"
}

// Strict is json.Unmarshal that fails on an unknown field, at any depth, and on trailing data.
func Strict(data []byte, v any) error {
	dec := json.NewDecoder(bytes.NewReader(data))
	dec.DisallowUnknownFields()
	if err := dec.Decode(v); err != nil {
		return err
	}
	if _, err := dec.Token(); !errors.Is(err, io.EOF) {
		return errors.New("json: data after the value")
	}
	return checkKeys(data, reflect.TypeOf(v))
}

func needsCheck(t reflect.Type) bool {
	if v, ok := holds.Load(t); ok {
		return v.(bool)
	}
	found := reachesChecker(t, map[reflect.Type]bool{})
	holds.Store(t, found)
	return found
}

func reachesChecker(t reflect.Type, seen map[reflect.Type]bool) bool {
	if seen[t] {
		return false
	}
	seen[t] = true
	if t.Kind() == reflect.Pointer {
		return reachesChecker(t.Elem(), seen)
	}
	if reflect.PointerTo(t).Implements(keyCheckerType) {
		return true
	}
	if reflect.PointerTo(t).Implements(unmarshalerType) {
		return false
	}
	switch t.Kind() {
	case reflect.Slice, reflect.Array, reflect.Map:
		return reachesChecker(t.Elem(), seen)
	case reflect.Struct:
		for _, f := range jsonFields(t) {
			if reachesChecker(f.Type, seen) {
				return true
			}
		}
	}
	return false
}

// jsonFields are the fields encoding/json fills, by their wire name.
func jsonFields(t reflect.Type) map[string]reflect.StructField {
	out := map[string]reflect.StructField{}
	for _, f := range reflect.VisibleFields(t) {
		name, _, _ := strings.Cut(f.Tag.Get("json"), ",")
		if !f.IsExported() || name == "-" || (f.Anonymous && name == "") {
			continue
		}
		if name == "" {
			name = f.Name
		}
		out[name] = f
	}
	return out
}

// checkKeys walks data, already decoded into a t, down to every KeyChecker.
func checkKeys(data json.RawMessage, t reflect.Type) error {
	if !needsCheck(t) || string(bytes.TrimSpace(data)) == "null" {
		return nil
	}
	if t.Kind() == reflect.Pointer {
		return checkKeys(data, t.Elem())
	}
	if reflect.PointerTo(t).Implements(keyCheckerType) {
		return reflect.New(t).Interface().(KeyChecker).CheckKeys(data)
	}
	switch t.Kind() {
	case reflect.Slice, reflect.Array:
		var items []json.RawMessage
		if err := json.Unmarshal(data, &items); err != nil {
			return err
		}
		for _, item := range items {
			if err := checkKeys(item, t.Elem()); err != nil {
				return err
			}
		}
	case reflect.Map, reflect.Struct:
		var object map[string]json.RawMessage
		if err := json.Unmarshal(data, &object); err != nil {
			return err
		}
		var fields map[string]reflect.StructField
		if t.Kind() == reflect.Struct {
			fields = jsonFields(t)
		}
		for key, value := range object {
			elem, ok := elemType(t, fields, key)
			if !ok {
				continue
			}
			if err := checkKeys(value, elem); err != nil {
				return err
			}
		}
	}
	return nil
}

// elemType is the type key decodes into; a struct matches names without case, as encoding/json.
func elemType(t reflect.Type, fields map[string]reflect.StructField, key string) (reflect.Type, bool) {
	if t.Kind() == reflect.Map {
		return t.Elem(), true
	}
	if f, ok := fields[key]; ok {
		return f.Type, true
	}
	for name, f := range fields {
		if strings.EqualFold(name, key) {
			return f.Type, true
		}
	}
	return nil, false
}
