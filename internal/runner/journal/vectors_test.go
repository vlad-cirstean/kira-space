package journal

import (
	"bytes"
	"context"
	"encoding/hex"
	"encoding/json"
	"errors"
	"flag"
	"hash/crc32"
	"io"
	"io/fs"
	"maps"
	"os"
	"path/filepath"
	"slices"
	"testing"
)

var update = flag.Bool("update", false, "rewrite the recorded journal folders")

// The folders the Rust journal is checked against.
const vectorDir = "../../../apps/kira-space-gpui/crates/kira-runner-journal/testdata"

// vectorOp appends Len bytes of Byte. Dropped appends it on a full disk and cancels the wait.
type vectorOp struct {
	Kind    Kind `json:"kind"`
	Byte    byte `json:"byte"`
	Len     int  `json:"len"`
	Dropped bool `json:"dropped,omitempty"`
}

// vectorDamage changes one file after the session closed: cuts Cut bytes off its end, or flips
// the byte at Flip.
type vectorDamage struct {
	File string `json:"file"`
	Cut  int    `json:"cut,omitempty"`
	Flip int    `json:"flip,omitempty"`
}

type vectorRecord struct {
	Kind    Kind   `json:"kind"`
	Seq     uint64 `json:"seq"`
	Payload string `json:"payload"`
}

type vectorReport struct {
	TruncatedBytes int64 `json:"truncatedBytes"`
	Corrupt        bool  `json:"corrupt"`
}

type vectorFile struct {
	Name string `json:"name"`
	Len  int    `json:"len"`
	CRC  uint32 `json:"crc32c"`
}

type vector struct {
	SegmentSize  int64          `json:"segmentSize"`
	OutputRetain int64          `json:"outputRetain"`
	Ops          []vectorOp     `json:"ops"`
	Damage       []vectorDamage `json:"damage,omitempty"`
	// What opening the recorded folder gives.
	Output  vectorReport   `json:"output"`
	Events  vectorReport   `json:"events"`
	Records []vectorRecord `json:"records"`
	Files   []vectorFile   `json:"files"`
}

func vectorCases() map[string]vector {
	mixed := func(n int) []vectorOp {
		kinds := []Kind{KindOutput, KindOutput, KindLine, KindHook, KindMeta, KindOutput, KindExit}
		ops := make([]vectorOp, n)
		for i := range ops {
			ops[i] = vectorOp{Kind: kinds[i%len(kinds)], Byte: byte('a' + i%26), Len: i * 11 % 90}
		}
		return ops
	}
	hooks := func(n int) []vectorOp {
		ops := make([]vectorOp, n)
		for i := range ops {
			ops[i] = vectorOp{Kind: KindHook, Byte: 'h', Len: 30}
		}
		return ops
	}
	return map[string]vector{
		// Numbers past one varint byte, and several sealed segments in both logs.
		"segments": {SegmentSize: 512, Ops: mixed(90)},
		// Small enough that retention trims output several times.
		"retention": {SegmentSize: 256, OutputRetain: 512, Ops: mixed(60)},
		"torn-tail": {SegmentSize: 300, Ops: hooks(20), Damage: []vectorDamage{
			{File: "events/00000000000000000017.seg", Cut: 11},
		}},
		"corrupt-middle": {SegmentSize: 300, Ops: hooks(20), Damage: []vectorDamage{
			{File: "events/00000000000000000009-00000000000000000016.seg", Flip: 130},
		}},
		"disk-gap": {SegmentSize: 300, Ops: []vectorOp{
			{Kind: KindOutput, Byte: 'a', Len: 5},
			{Kind: KindOutput, Byte: 'b', Len: 7, Dropped: true},
			{Kind: KindHook, Byte: 'c', Len: 5},
		}},
	}
}

func vectorOptions(v vector, filesystem FS) SessionOptions {
	retain := v.OutputRetain
	if retain == 0 {
		retain = -1
	}
	return SessionOptions{FS: filesystem, SegmentSize: v.SegmentSize, OutputRetain: retain, SyncInterval: -1}
}

// folderFiles maps every file under dir by its slash path.
func folderFiles(t *testing.T, dir string) map[string][]byte {
	t.Helper()
	files := map[string][]byte{}
	err := filepath.WalkDir(dir, func(path string, d fs.DirEntry, err error) error {
		if err != nil || d.IsDir() {
			return err
		}
		name, err := filepath.Rel(dir, path)
		if err != nil {
			return err
		}
		files[filepath.ToSlash(name)], err = os.ReadFile(path)
		return err
	})
	if err != nil {
		t.Fatal(err)
	}
	return files
}

func writeVectorFile(t *testing.T, path string, data []byte) {
	t.Helper()
	if err := os.MkdirAll(filepath.Dir(path), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, data, 0o644); err != nil {
		t.Fatal(err)
	}
}

// recordVector runs one case and returns the files of its folder, expected.json included.
func recordVector(t *testing.T, v vector) map[string][]byte {
	t.Helper()
	dir := t.TempDir()
	disk := &diskFS{FS: OS}
	s, err := OpenSession(dir, vectorOptions(v, disk))
	if err != nil {
		t.Fatal(err)
	}
	cancelled, cancel := context.WithCancel(context.Background())
	cancel()
	for _, op := range v.Ops {
		payload := bytes.Repeat([]byte{op.Byte}, op.Len)
		if !op.Dropped {
			_, err = s.Append(op.Kind, payload)
		} else {
			disk.full.Store(true)
			if _, err = s.AppendWait(cancelled, op.Kind, payload); errors.Is(err, context.Canceled) {
				err = nil
			}
			disk.full.Store(false)
		}
		if err != nil {
			t.Fatal(err)
		}
	}
	if err := s.Close(); err != nil {
		t.Fatal(err)
	}
	for _, d := range v.Damage {
		path := filepath.Join(dir, d.File)
		data, err := os.ReadFile(path)
		if err != nil {
			t.Fatal(err)
		}
		if d.Cut > 0 {
			data = data[:len(data)-d.Cut]
		} else {
			data[d.Flip] ^= 0xff
		}
		writeVectorFile(t, path, data)
	}

	out := map[string][]byte{}
	for name, data := range folderFiles(t, dir) {
		out["journal/"+name] = data
	}
	s, err = OpenSession(dir, vectorOptions(v, OS))
	if err != nil {
		t.Fatal(err)
	}
	rec := s.Recovery()
	v.Output = vectorReport(rec.Output)
	v.Events = vectorReport(rec.Events)
	r, err := s.Read(1)
	if err != nil {
		t.Fatal(err)
	}
	for {
		record, err := r.Next()
		if errors.Is(err, io.EOF) {
			break
		}
		if err != nil {
			t.Fatal(err)
		}
		v.Records = append(v.Records, vectorRecord{record.Kind, record.Seq, hex.EncodeToString(record.Payload)})
	}
	if err := errors.Join(r.Close(), s.Close()); err != nil {
		t.Fatal(err)
	}
	after := folderFiles(t, dir)
	for _, name := range slices.Sorted(maps.Keys(after)) {
		v.Files = append(v.Files, vectorFile{name, len(after[name]), crc32.Checksum(after[name], castagnoli)})
	}
	expected, err := json.MarshalIndent(v, "", "  ")
	if err != nil {
		t.Fatal(err)
	}
	out["expected.json"] = append(expected, '\n')
	return out
}

// TestRustFolders records the folders the Rust journal reads and writes. A difference means the
// format or the recovery changed here; -update rewrites them.
func TestRustFolders(t *testing.T) {
	for name, v := range vectorCases() {
		t.Run(name, func(t *testing.T) {
			got := recordVector(t, v)
			dir := filepath.Join(vectorDir, name)
			if *update {
				if err := os.RemoveAll(dir); err != nil {
					t.Fatal(err)
				}
				for file, data := range got {
					writeVectorFile(t, filepath.Join(dir, file), data)
				}
				return
			}
			want := folderFiles(t, dir)
			for _, file := range slices.Sorted(maps.Keys(want)) {
				if _, ok := got[file]; !ok {
					t.Errorf("%s is recorded and no longer written", file)
				}
			}
			for _, file := range slices.Sorted(maps.Keys(got)) {
				if !bytes.Equal(got[file], want[file]) {
					t.Errorf("%s differs from the recorded one", file)
				}
			}
		})
	}
}
