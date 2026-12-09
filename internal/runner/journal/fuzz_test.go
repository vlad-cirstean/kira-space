package journal

import (
	"os"
	"testing"
)

// Recovered records equal what was written, in order. Without corruption they form an exact
// prefix; a second recover changes nothing.
func FuzzJournalRecover(f *testing.F) {
	f.Add([]byte{})
	f.Add([]byte{2, 0, 9, 0})
	f.Add([]byte{1, 0, 40, 1})
	f.Add([]byte{0, 0, 3, 7, 3, 1, 0, 0})
	f.Add([]byte{255, 255, 255, 255, 0, 0, 0, 0, 1, 0, 5, 3})
	f.Fuzz(func(t *testing.T, ops []byte) {
		dir := t.TempDir()
		want := writeLog(t, dir, 40, 300)
		files := segFiles(t, dir)
		for i := 0; i+4 <= len(ops); i += 4 {
			path := files[int(ops[i])%len(files)]
			b, err := os.ReadFile(path)
			if err != nil {
				t.Fatal(err)
			}
			off := (int(ops[i+1])<<8 | int(ops[i+2]))
			if ops[i+3]&1 == 0 {
				b = b[:off%(len(b)+1)]
			} else if len(b) > 0 {
				b[off%len(b)] ^= ops[i+3] | 1
			}
			if err := os.WriteFile(path, b, 0o600); err != nil {
				t.Fatal(err)
			}
		}
		l, rep, err := OpenLog(dir, LogOptions{SegmentSize: 300})
		if err != nil {
			t.Fatal(err)
		}
		got := readLog(t, l)
		var prev uint64
		for i, g := range got {
			if g.Seq <= prev || g.Seq > uint64(len(want)) || !sameRecord(g, want[g.Seq-1]) {
				t.Fatalf("record %d: %+v is not what was written", i, g)
			}
			prev = g.Seq
			if !rep.Corrupt && g.Seq != uint64(i+1) {
				t.Fatalf("no corruption reported but record %d has seq %d", i, g.Seq)
			}
		}
		if err := l.Close(); err != nil {
			t.Fatal(err)
		}
		l, rep2, err := OpenLog(dir, LogOptions{SegmentSize: 300})
		if err != nil {
			t.Fatal(err)
		}
		defer l.Close()
		again := readLog(t, l)
		if rep2.TruncatedBytes != 0 || rep2.Corrupt || len(again) != len(got) {
			t.Fatalf("recover not idempotent: %+v, %d then %d records", rep2, len(got), len(again))
		}
		for i := range again {
			if !sameRecord(again[i], got[i]) {
				t.Fatalf("record %d changed on second recover", i)
			}
		}
	})
}
