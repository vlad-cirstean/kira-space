package proto

import (
	"bytes"
	"encoding/binary"
	"encoding/hex"
	"encoding/json"
	"errors"
	"flag"
	"fmt"
	"io"
	"maps"
	"os"
	"reflect"
	"slices"
	"strings"
	"testing"
)

var update = flag.Bool("update", false, "rewrite the recorded messages")

// The frames and payloads the Rust protocol is checked against.
const vectorFile = "../../../apps/kira-space-gpui/crates/kira-runner-proto/testdata/messages.json"

type messageVector struct {
	Name string `json:"name"`
	Hex  string `json:"hex"`
}

type refusedVector struct {
	Name string `json:"name"`
	Hex  string `json:"hex"`
	// What reading it gives here: ok, closed, truncated, tooLarge, malformed or unknown.
	Want string `json:"want"`
}

type digestVector struct {
	Name   string `json:"name"`
	Frame  string `json:"frame"`
	Digest string `json:"digest"`
}

type vectors struct {
	Messages []messageVector `json:"messages"`
	Payloads []messageVector `json:"payloads"`
	Refused  []refusedVector `json:"refused"`
	Digests  []digestVector  `json:"digests"`
}

// fill gives every field a value that is not zero, of varying width, so that a field read under
// the wrong name or in the wrong place changes the bytes.
func fill(v reflect.Value, n *int) {
	*n++
	wide := func(bits int) uint64 { return 1<<(*n%(bits-1)) + uint64(*n%100) }
	switch v.Kind() {
	case reflect.String:
		v.SetString(fmt.Sprintf("s%d", *n))
	case reflect.Bool:
		v.SetBool(true)
	case reflect.Int, reflect.Int64:
		i := int64(wide(62))
		if *n%2 == 0 {
			i = -i
		}
		v.SetInt(i)
	case reflect.Uint, reflect.Uint64:
		v.SetUint(wide(62))
	case reflect.Uint8:
		v.SetUint(wide(7))
	case reflect.Uint16:
		v.SetUint(wide(15))
	case reflect.Uint32:
		v.SetUint(wide(31))
	case reflect.Slice:
		v.Set(reflect.MakeSlice(v.Type(), 2, 2))
		fill(v.Index(0), n)
		fill(v.Index(1), n)
	case reflect.Array:
		for i := range v.Len() {
			fill(v.Index(i), n)
		}
	case reflect.Pointer:
		v.Set(reflect.New(v.Type().Elem()))
		fill(v.Elem(), n)
	case reflect.Struct:
		for i := range v.NumField() {
			if v.Type().Field(i).Type != reflect.TypeFor[Head]() {
				fill(v.Field(i), n)
			}
		}
	default:
		panic("no vector value for " + v.Type().String())
	}
}

func messageVectors(t *testing.T) []messageVector {
	var out []messageVector
	for _, id := range slices.Sorted(maps.Keys(byID)) {
		typ := byID[id].typ
		full := reflect.New(typ)
		n := int(id)
		fill(full.Elem(), &n)
		for name, v := range map[string]reflect.Value{"full": full, "zero": reflect.New(typ)} {
			frame := frameOf(t, v.Interface().(Message))
			out = append(out, messageVector{fmt.Sprintf("%s/%s", typ.Name(), name), hex.EncodeToString(frame)})
		}
	}
	slices.SortFunc(out, func(a, b messageVector) int { return strings.Compare(a.Name, b.Name) })
	return out
}

func payloadVectors(t *testing.T) []messageVector {
	var out []messageVector
	for _, v := range []any{&ExitPayload{}, &HookPayload{}, &LinePayload{}, &MetaPayload{}} {
		typ := reflect.TypeOf(v).Elem()
		full := reflect.New(typ)
		n := len(out)
		fill(full.Elem(), &n)
		for _, c := range []struct {
			name string
			v    any
		}{{"full", full.Interface()}, {"zero", v}} {
			b, err := Encode(c.v)
			if err != nil {
				t.Fatal(err)
			}
			out = append(out, messageVector{typ.Name() + "/" + c.name, hex.EncodeToString(b)})
		}
	}
	return out
}

// errorBody is an Error message with one more key "x" holding value.
func errorBody(value []byte) []byte {
	return append([]byte{0xa2, 0x61, 't', 0x04, 0x61, 'x'}, value...)
}

func verdict(t *testing.T, in []byte) string {
	_, err := ReadFrame(bytes.NewReader(in))
	var unknown *UnknownTypeError
	switch {
	case err == nil:
		return "ok"
	case errors.As(err, &unknown):
		return "unknown"
	case errors.Is(err, ErrFrameTooLarge):
		return "tooLarge"
	case errors.Is(err, ErrMalformed):
		return "malformed"
	case errors.Is(err, io.ErrUnexpectedEOF):
		return "truncated"
	case errors.Is(err, io.EOF):
		return "closed"
	}
	t.Fatalf("%x: %v", in, err)
	return ""
}

func refusedVectors(t *testing.T) []refusedVector {
	array := func(n int) []byte { return append([]byte{0x99, byte(n >> 8), byte(n)}, make([]byte, n)...) }
	cases := []struct {
		name string
		in   []byte
	}{
		{"clean end", nil},
		{"cut header", []byte{0x80}},
		{"cut payload", append(binary.AppendUvarint(nil, 50), 0xa1)},
		{"too large", binary.AppendUvarint(nil, MaxFrame+1)},
		{"empty", []byte{0}},
		{"varint overflow", bytes.Repeat([]byte{0xff}, 11)},
		{"not a map", rawFrame([]byte{0x05})},
		{"array for a map", rawFrame([]byte{0x81, 0x04})},
		{"array for a nested struct", rawFrame([]byte{0xa2, 0x61, 't', 0x02, 0x64, 'h', 'o', 's', 't', 0x80})},
		{"missing t", rawFrame(mustCBOR(t, map[string]any{"code": "x"}))},
		{"t as text", rawFrame(mustCBOR(t, map[string]any{"t": "4"}))},
		{"field of another kind", rawFrame(mustCBOR(t, map[string]any{"t": 4, "code": 1}))},
		{"unknown type", rawFrame(mustCBOR(t, struct {
			T     int    `cbor:"t"`
			Extra string `cbor:"extra"`
		}{250, "x"}))},
		{"unknown key", rawFrame(errorBody([]byte{0x01}))},
		{"duplicate key", rawFrame([]byte{0xa2, 0x61, 't', 0x04, 0x61, 't', 0x04})},
		{"indefinite map", rawFrame([]byte{0xbf, 0x61, 't', 0x04, 0xff})},
		{"indefinite text", rawFrame(errorBody([]byte{0x7f, 0x61, 'a', 0xff}))},
		{"tag", rawFrame(errorBody([]byte{0xc1, 0x00}))},
		{"bad utf8 in a field", rawFrame([]byte{0xa2, 0x61, 't', 0x04, 0x64, 'c', 'o', 'd', 'e', 0x61, 0xff})},
		{"trailing bytes", rawFrame(append(mustCBOR(t, map[string]any{"t": 4}), 0))},
		{"array of 4096", rawFrame(errorBody(array(4096)))},
		{"array of 4097", rawFrame(errorBody(array(4097)))},
	}
	for depth := 14; depth <= 18; depth++ {
		cases = append(cases, struct {
			name string
			in   []byte
		}{fmt.Sprintf("nesting %d", depth), rawFrame(errorBody(append(bytes.Repeat([]byte{0x81}, depth-1), 0x00)))})
	}
	out := make([]refusedVector, len(cases))
	for i, c := range cases {
		out[i] = refusedVector{c.name, hex.EncodeToString(c.in), verdict(t, c.in)}
	}
	return out
}

func digestVectors(t *testing.T) []digestVector {
	full := &Spawn{}
	n := 0
	fill(reflect.ValueOf(full).Elem(), &n)
	specs := map[string]*Spawn{
		"empty":   {},
		"full":    full,
		"typical": {SpawnSpec: SpawnSpec{Session: "a", Mode: ModePipe, Argv: []string{"claude", "-p"}, Tag: Tag{Kind: TagRun}}},
	}
	var out []digestVector
	for _, name := range slices.Sorted(maps.Keys(specs)) {
		s := specs[name]
		out = append(out, digestVector{name, hex.EncodeToString(frameOf(t, s)), s.Digest()})
	}
	return out
}

// TestRustVectors records what the Rust protocol reads and writes. A difference means the wire
// changed here; -update rewrites the file.
func TestRustVectors(t *testing.T) {
	got, err := json.MarshalIndent(vectors{
		Messages: messageVectors(t),
		Payloads: payloadVectors(t),
		Refused:  refusedVectors(t),
		Digests:  digestVectors(t),
	}, "", "  ")
	if err != nil {
		t.Fatal(err)
	}
	got = append(got, '\n')
	if *update {
		if err := os.WriteFile(vectorFile, got, 0o644); err != nil {
			t.Fatal(err)
		}
		return
	}
	want, err := os.ReadFile(vectorFile)
	if err != nil {
		t.Fatal(err)
	}
	if !bytes.Equal(got, want) {
		t.Error("the recorded messages differ from what this package writes")
	}
}
