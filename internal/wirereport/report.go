// Package wirereport appends every wire value a test produces to a raw file for cmd/wirerecord.
// Two producers: the recorder's build overlay, which adds the entry points it calls from inside the
// app's functions, and the flow harness that drives the backend as a program, which calls it with
// what crosses the pipes. Nothing shipped imports it.
package wirereport

import (
	"encoding/binary"
	"encoding/json"
	"fmt"
	"hash/maphash"
	"os"
	"path/filepath"
	"sync"

	"github.com/kirathecat/kira-studio/internal/fileservice"
)

// The variables naming the folder the raw files go to: the recorder sets EnvOut for the tests it
// runs, and a person keeps the values of a run with EnvRaw.
const (
	EnvOut = "KIRA_WIRE_OUT"
	EnvRaw = "KIRA_WIRE_RAW"
)

type record struct {
	Kind string          `json:"k"`
	Name string          `json:"n"`
	OK   bool            `json:"ok"`
	Root string          `json:"root"`
	V    json.RawMessage `json:"v"`
}

var (
	mu   sync.Mutex
	out  = map[string]*os.File{}
	seed = maphash.MakeSeed()
	seen = map[uint64]bool{}
)

// Sink records the values of the app whose temporary root is Root, which the recorder replaces.
type Sink struct{ Root string }

// Recording reports whether a folder is named.
func Recording() bool { return dir() != "" }

func dir() string {
	if d := os.Getenv(EnvOut); d != "" {
		return d
	}
	return os.Getenv(EnvRaw)
}

// Put appends one value once.
func (s Sink) Put(kind, name string, ok bool, v []byte) {
	to := dir()
	if to == "" || len(v) == 0 || string(v) == "null" && kind == "event" {
		return
	}
	line, err := json.Marshal(record{Kind: kind, Name: name, OK: ok, Root: s.Root, V: v})
	if err != nil {
		return
	}
	line = append(line, '\n')
	mu.Lock()
	defer mu.Unlock()
	h := maphash.Bytes(seed, append([]byte(to), line...))
	if seen[h] {
		return
	}
	seen[h] = true
	f := out[to]
	if f == nil {
		abs, err := filepath.Abs(to)
		if err != nil || fileservice.HostPrivate().MkdirAll(abs) != nil {
			return
		}
		f, err = os.OpenFile(filepath.Join(to, fmt.Sprintf("%d.jsonl", os.Getpid())), os.O_CREATE|os.O_APPEND|os.O_WRONLY, 0o600)
		if err != nil {
			return
		}
		out[to] = f
	}
	_, _ = f.Write(line)
}

// EngineFrame records a request frame sent to the engine stream.
func (s Sink) EngineFrame(raw []byte) {
	var f struct {
		Kind string `json:"kind"`
	}
	if json.Unmarshal(raw, &f) == nil && f.Kind == "req" {
		s.Put("toGo", "adapterhost.requestFrame", true, raw)
	}
}

// GraphIn records a frame sent to the graph stream.
func (s Sink) GraphIn(raw []byte) {
	var f struct {
		T      string          `json:"t"`
		Params json.RawMessage `json:"params"`
	}
	if json.Unmarshal(raw, &f) != nil {
		return
	}
	switch f.T {
	case "open", "credit", "cancel":
		s.Put("toGo", "graphplane.inFrame", true, raw)
	}
	if f.T == "open" && len(f.Params) > 0 {
		s.Put("toGo", "gitrpc.GraphStreamParams", true, f.Params)
	}
}

// GraphOut records a frame of the graph stream, plain JSON or a header before binary data.
func (s Sink) GraphOut(b []byte) {
	if len(b) > 5 && b[0] == 0 {
		n := int(binary.BigEndian.Uint32(b[1:5]))
		if n > len(b)-5 {
			return
		}
		b = b[5 : 5+n]
	}
	var h struct {
		Chunk json.RawMessage `json:"chunk"`
	}
	if json.Unmarshal(b, &h) != nil {
		return
	}
	s.Put("toUi", "graphplane.outHeader", true, b)
	if len(h.Chunk) > 0 {
		s.Put("toUi", "gitrpc.graphChunk", true, h.Chunk)
	}
}
