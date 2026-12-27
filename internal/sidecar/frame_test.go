package sidecar

import (
	"bytes"
	"encoding/hex"
	"encoding/json"
	"errors"
	"io"
	"os"
	"testing"

	"github.com/kirathecat/kira-studio/internal/lenframe"
)

// testdata/frames.json is shared with the Rust codec, so both ends agree byte for byte.
type vectors struct {
	Protocol, MaxChunk int
	Frames             []struct {
		Name, Hex        string
		Lane             Lane
		More             bool
		ID               uint64
		Text, PayloadHex *string
	}
	Chunked struct {
		Frames   []string
		Messages []struct {
			Name       string
			Lane       Lane
			ID         uint64
			PayloadHex string
		}
	}
	Bad []struct {
		Name, Hex, Error string
		Zeros            int
	}
}

func load(t *testing.T) vectors {
	t.Helper()
	raw, err := os.ReadFile("testdata/frames.json")
	if err != nil {
		t.Fatal(err)
	}
	var v vectors
	if err := json.Unmarshal(raw, &v); err != nil {
		t.Fatal(err)
	}
	return v
}

func unhex(t *testing.T, s string) []byte {
	t.Helper()
	b, err := hex.DecodeString(s)
	if err != nil {
		t.Fatal(err)
	}
	return b
}

func TestFrameVectors(t *testing.T) {
	v := load(t)
	if v.Protocol != Protocol || v.MaxChunk != MaxChunk {
		t.Fatalf("vectors are for protocol %d, chunk %d", v.Protocol, v.MaxChunk)
	}
	for _, c := range v.Frames {
		var payload []byte
		if c.Text != nil {
			payload = []byte(*c.Text)
		} else {
			payload = unhex(t, *c.PayloadHex)
		}
		wire := unhex(t, c.Hex)
		got, err := ReadFrame(bytes.NewReader(wire))
		if err != nil {
			t.Errorf("%s: %v", c.Name, err)
			continue
		}
		if got.Lane != c.Lane || got.More != c.More || got.ID != c.ID || !bytes.Equal(got.Payload, payload) {
			t.Errorf("%s: decoded %+v", c.Name, got)
		}
		again, err := AppendFrame(nil, Frame{Lane: c.Lane, More: c.More, ID: c.ID, Payload: payload})
		if err != nil || !bytes.Equal(again, wire) {
			t.Errorf("%s: encoded %x, %v", c.Name, again, err)
		}
	}
}

func TestChunkedVectors(t *testing.T) {
	v := load(t)
	var stream bytes.Buffer
	for _, f := range v.Chunked.Frames {
		stream.Write(unhex(t, f))
	}
	type key struct {
		lane Lane
		id   uint64
	}
	partial, done := map[key][]byte{}, []key{}
	whole := map[key][]byte{}
	for {
		f, err := ReadFrame(&stream)
		if errors.Is(err, io.EOF) {
			break
		}
		if err != nil {
			t.Fatal(err)
		}
		k := key{f.Lane, f.ID}
		partial[k] = append(partial[k], f.Payload...)
		if !f.More {
			whole[k], done = partial[k], append(done, k)
			delete(partial, k)
		}
	}
	for i, m := range v.Chunked.Messages {
		k := key{m.Lane, m.ID}
		if i >= len(done) || done[i] != k || !bytes.Equal(whole[k], unhex(t, m.PayloadHex)) {
			t.Errorf("%s: got %q", m.Name, whole[k])
		}
	}
}

func TestBadFrameVectors(t *testing.T) {
	want := map[string]error{
		"eof": io.EOF, "truncated": io.ErrUnexpectedEOF,
		"malformed": lenframe.ErrMalformed, "too-large": lenframe.ErrTooLarge,
	}
	for _, c := range load(t).Bad {
		in := append(unhex(t, c.Hex), make([]byte, c.Zeros)...)
		if _, err := ReadFrame(bytes.NewReader(in)); !errors.Is(err, want[c.Error]) || want[c.Error] == nil {
			t.Errorf("%s: got %v, want %s", c.Name, err, c.Error)
		}
	}
}
