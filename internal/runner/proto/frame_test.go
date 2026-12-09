package proto

import (
	"bytes"
	"encoding/binary"
	"errors"
	"io"
	"reflect"
	"strings"
	"testing"

	"github.com/fxamacker/cbor/v2"
)

func frameOf(t testing.TB, m Message) []byte {
	t.Helper()
	var b bytes.Buffer
	if err := WriteFrame(&b, m); err != nil {
		t.Fatal(err)
	}
	return b.Bytes()
}

func rawFrame(payload []byte) []byte {
	return append(binary.AppendUvarint(nil, uint64(len(payload))), payload...)
}

func mustCBOR(t testing.TB, v any) []byte {
	t.Helper()
	b, err := cbor.Marshal(v)
	if err != nil {
		t.Fatal(err)
	}
	return b
}

func seedFrames(t testing.TB) [][]byte {
	hello := frameOf(t, &Hello{Proto: 1, MinProto: 1, KiraVersion: "0.3.32"})
	return [][]byte{
		hello,
		frameOf(t, &HelloAck{Proto: 1, RunnerVersion: "0.3.32", Host: HostInfo{OS: "linux", Arch: "amd64", UID: 1000, Home: "/home/k"}}),
		frameOf(t, &HelloReject{Reason: "no", Supported: [2]uint{1, 1}}),
		frameOf(t, &Error{Code: CodeUnsupported, Message: "x", ReqID: 7}),
		hello[:len(hello)/2],
		rawFrame(mustCBOR(t, map[string]any{"t": 99, "x": 1})),
		rawFrame(mustCBOR(t, map[string]any{"proto": 1})),
		rawFrame([]byte{0xa2, 0x61, 't', 0x01, 0x61, 't', 0x01}),
		binary.AppendUvarint(nil, MaxFrame+1),
		{0x00},
		{0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff, 0xff},
	}
}

func FuzzFrameDecode(f *testing.F) {
	for _, s := range seedFrames(f) {
		f.Add(s)
	}
	f.Fuzz(func(t *testing.T, data []byte) {
		m, err := ReadFrame(bytes.NewReader(data))
		if err != nil {
			return
		}
		again, err := ReadFrame(bytes.NewReader(frameOf(t, m)))
		if err != nil {
			t.Fatalf("re-decode of encoded %T: %v", m, err)
		}
		if !reflect.DeepEqual(m, again) {
			t.Fatalf("round trip changed message: %+v vs %+v", m, again)
		}
	})
}

// The decode limits are several interacting rules; each row breaks exactly one.
func TestReadFrameRejects(t *testing.T) {
	deep := strings.Repeat("\x81", 40) + "\x00" // 40 nested arrays
	bigArray := append([]byte{0x99, 0x10, 0x01}, make([]byte, 4097)...)
	var manyPairs bytes.Buffer
	manyPairs.Write([]byte{0xb9, 0x01, 0x01}) // map of 257 pairs
	for i := 0; i < 257; i++ {
		manyPairs.Write(mustCBOR(t, i))
		manyPairs.WriteByte(0)
	}
	cases := []struct {
		name string
		in   []byte
		want error
	}{
		{"too large", binary.AppendUvarint(nil, MaxFrame+1), ErrFrameTooLarge},
		{"empty", []byte{0}, ErrMalformed},
		{"varint overflow", bytes.Repeat([]byte{0xff}, 11), ErrMalformed},
		{"duplicate key", rawFrame([]byte{0xa2, 0x61, 't', 0x01, 0x61, 't', 0x01}), ErrMalformed},
		{"deep nesting", rawFrame(append([]byte{0xa1, 0x61, 'x'}, []byte(deep)...)), ErrMalformed},
		{"array limit", rawFrame(append([]byte{0xa1, 0x61, 'x'}, bigArray...)), ErrMalformed},
		{"map limit", rawFrame(manyPairs.Bytes()), ErrMalformed},
		{"trailing data", rawFrame(append(mustCBOR(t, map[string]any{"t": 4}), 0)), ErrMalformed},
		{"missing t", rawFrame(mustCBOR(t, map[string]any{"code": "x"})), ErrMalformed},
		{"not a map", rawFrame(mustCBOR(t, 5)), ErrMalformed},
		{"cut payload", append(binary.AppendUvarint(nil, 50), 0xa1), io.ErrUnexpectedEOF},
		{"cut header", []byte{0x80}, io.ErrUnexpectedEOF},
		{"clean end", nil, io.EOF},
	}
	for _, c := range cases {
		_, err := ReadFrame(bytes.NewReader(c.in))
		if !errors.Is(err, c.want) {
			t.Errorf("%s: got %v, want %v", c.name, err, c.want)
		}
	}
}

func TestReadFrameUnknownTypeKeepsLink(t *testing.T) {
	var link bytes.Buffer
	link.Write(rawFrame(mustCBOR(t, map[string]any{"t": 250, "extra": "x"})))
	link.Write(frameOf(t, &Error{Code: "c", Message: "m"}))
	_, err := ReadFrame(&link)
	var u *UnknownTypeError
	if !errors.As(err, &u) || u.T != 250 || u.Reply().Code != CodeUnsupported {
		t.Fatalf("got %v", err)
	}
	m, err := ReadFrame(&link)
	if err != nil || Type(m) != TypeError {
		t.Fatalf("next frame: %v %v", m, err)
	}
}

func TestUnknownFieldsIgnored(t *testing.T) {
	m, err := ReadFrame(bytes.NewReader(rawFrame(mustCBOR(t, map[string]any{"t": 1, "proto": 2, "minProto": 1, "kiraVersion": "v", "future": []int{1}}))))
	if err != nil {
		t.Fatal(err)
	}
	if h := m.(*Hello); h.Proto != 2 || h.MinProto != 1 {
		t.Fatalf("%+v", h)
	}
}
