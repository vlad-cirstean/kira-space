package journal

import (
	"bytes"
	"context"
	"errors"
	"fmt"
	"io"
	"io/fs"
	"os"
	"path/filepath"
	"sort"
	"sync/atomic"
	"syscall"
	"testing"
	"time"
)

func payloadFor(seq uint64) []byte {
	return bytes.Repeat([]byte{byte('a' + seq%26)}, int(seq*7%90))
}

func kindFor(seq uint64) Kind { return []Kind{KindOutput, KindLine, KindHook}[seq%3] }

func writeLog(t testing.TB, dir string, n int, segSize int64) []Record {
	t.Helper()
	l, _, err := OpenLog(dir, LogOptions{SegmentSize: segSize})
	if err != nil {
		t.Fatal(err)
	}
	var want []Record
	for seq := uint64(1); seq <= uint64(n); seq++ {
		r := Record{Kind: kindFor(seq), Seq: seq, Payload: payloadFor(seq)}
		if err := l.Append(r); err != nil {
			t.Fatal(err)
		}
		want = append(want, r)
	}
	if err := l.Close(); err != nil {
		t.Fatal(err)
	}
	return want
}

func readLog(t testing.TB, l *Log) []Record {
	t.Helper()
	r, err := l.reader(1, false)
	if err != nil {
		t.Fatal(err)
	}
	defer r.Close()
	var got []Record
	for {
		rec, err := r.Next()
		if errors.Is(err, io.EOF) {
			return got
		}
		if err != nil {
			t.Fatal(err)
		}
		got = append(got, rec)
	}
}

func segFiles(t testing.TB, dir string) []string {
	t.Helper()
	m, err := filepath.Glob(filepath.Join(dir, "*"+segExt))
	if err != nil {
		t.Fatal(err)
	}
	sort.Strings(m)
	return m
}

func sameRecord(a, b Record) bool {
	return a.Kind == b.Kind && a.Seq == b.Seq && bytes.Equal(a.Payload, b.Payload)
}

// A cut at any byte of the last segment recovers every complete record before it, silently.
func TestRecoverTornTail(t *testing.T) {
	base := t.TempDir()
	want := writeLog(t, base, 30, 400)
	files := segFiles(t, base)
	last := files[len(files)-1]
	full, err := os.ReadFile(last)
	if err != nil {
		t.Fatal(err)
	}
	// Records in the last segment, in order, to compute the expected survivors per cut.
	named, _, _ := parseSegName(filepath.Base(last))
	firstInLast := int(named - 1)
	for cut := 0; cut <= len(full); cut++ {
		dir := t.TempDir()
		for _, f := range files[:len(files)-1] {
			b, _ := os.ReadFile(f)
			if err := os.WriteFile(filepath.Join(dir, filepath.Base(f)), b, 0o600); err != nil {
				t.Fatal(err)
			}
		}
		if err := os.WriteFile(filepath.Join(dir, filepath.Base(last)), full[:cut], 0o600); err != nil {
			t.Fatal(err)
		}
		l, rep, err := OpenLog(dir, LogOptions{SegmentSize: 400})
		if err != nil {
			t.Fatal(err)
		}
		if rep.Corrupt {
			t.Fatalf("cut %d: torn tail reported corrupt", cut)
		}
		got := readLog(t, l)
		if len(got) < firstInLast || len(got) > len(want) {
			t.Fatalf("cut %d: %d records", cut, len(got))
		}
		for i, g := range got {
			if !sameRecord(g, want[i]) {
				t.Fatalf("cut %d: record %d differs", cut, i)
			}
		}
		// Appending after recover continues the seq run and survives another recover.
		next := l.LastSeq() + 1
		if err := l.Append(Record{Kind: KindMeta, Seq: next, Payload: []byte("x")}); err != nil {
			t.Fatal(err)
		}
		if err := l.Close(); err != nil {
			t.Fatal(err)
		}
		l2, rep2, err := OpenLog(dir, LogOptions{SegmentSize: 400})
		if err != nil {
			t.Fatal(err)
		}
		if rep2.TruncatedBytes != 0 || rep2.Corrupt || l2.LastSeq() != next {
			t.Fatalf("cut %d: second recover %+v last %d want %d", cut, rep2, l2.LastSeq(), next)
		}
		if err := l2.Close(); err != nil {
			t.Fatal(err)
		}
	}
}

// A bad record that is not at the tail ends its segment there; later segments stay readable and
// the session announces the loss with gap{corrupt}.
func TestRecoverMidCorruption(t *testing.T) {
	dir := t.TempDir()
	s, err := OpenSession(dir, SessionOptions{SegmentSize: 300, SyncInterval: -1})
	if err != nil {
		t.Fatal(err)
	}
	for i := 0; i < 40; i++ {
		if _, err := s.Append(KindHook, bytes.Repeat([]byte{'h'}, 30)); err != nil {
			t.Fatal(err)
		}
	}
	if err := s.Close(); err != nil {
		t.Fatal(err)
	}
	files := segFiles(t, filepath.Join(dir, "events"))
	if len(files) < 4 {
		t.Fatalf("want several segments, got %d", len(files))
	}
	b, _ := os.ReadFile(files[1])
	b[len(b)/2] ^= 0xff
	if err := os.WriteFile(files[1], b, 0o600); err != nil {
		t.Fatal(err)
	}
	s, err = OpenSession(dir, SessionOptions{SegmentSize: 300, SyncInterval: -1})
	if err != nil {
		t.Fatal(err)
	}
	defer s.Close()
	if !s.Recovery().Events.Corrupt || s.Recovery().Output.Corrupt {
		t.Fatalf("recovery %+v", s.Recovery())
	}
	r, err := s.Read(1)
	if err != nil {
		t.Fatal(err)
	}
	defer r.Close()
	var seqs []uint64
	var gaps int
	for {
		rec, err := r.Next()
		if errors.Is(err, io.EOF) {
			break
		}
		if err != nil {
			t.Fatal(err)
		}
		if len(seqs) > 0 && rec.Seq <= seqs[len(seqs)-1] {
			t.Fatalf("seq %d after %d", rec.Seq, seqs[len(seqs)-1])
		}
		seqs = append(seqs, rec.Seq)
		if rec.Kind == KindGap {
			g, err := DecodeGap(rec.Payload)
			if err != nil || g.Reason != GapCorrupt {
				t.Fatalf("gap %+v %v", g, err)
			}
			gaps++
		}
	}
	if gaps != 1 || seqs[len(seqs)-1] != 41 {
		t.Fatalf("gaps %d last %d", gaps, seqs[len(seqs)-1])
	}
	if len(seqs) >= 41 || len(seqs) < 20 {
		t.Fatalf("%d records survived", len(seqs))
	}
}

// Retention drops only output; events stay, seq order holds, and the loss is announced once as
// gap{retention} stamped with the newest lost output seq, across a restart too.
func TestRetentionKeepsEvents(t *testing.T) {
	dir := t.TempDir()
	opt := SessionOptions{SegmentSize: 512, OutputRetain: 2048, SyncInterval: -1}
	s, err := OpenSession(dir, opt)
	if err != nil {
		t.Fatal(err)
	}
	const total = 200
	hooks := 0
	for i := 1; i <= total; i++ {
		if i%10 == 0 {
			hooks++
			_, err = s.Append(KindHook, []byte("hook"))
		} else {
			_, err = s.Append(KindOutput, bytes.Repeat([]byte{'o'}, 100))
		}
		if err != nil {
			t.Fatal(err)
		}
	}
	check := func(s *Session) (lostTo uint64) {
		t.Helper()
		if s.LastSeq() != total {
			t.Fatalf("last seq %d", s.LastSeq())
		}
		r, err := s.Read(1)
		if err != nil {
			t.Fatal(err)
		}
		defer r.Close()
		seen := map[uint64]bool{}
		var prev uint64
		var gap Gap
		var gapSeq uint64
		var outBytes, gotHooks int
		for {
			rec, err := r.Next()
			if errors.Is(err, io.EOF) {
				break
			}
			if err != nil {
				t.Fatal(err)
			}
			if rec.Seq <= prev {
				t.Fatalf("seq %d after %d", rec.Seq, prev)
			}
			prev = rec.Seq
			seen[rec.Seq] = true
			switch rec.Kind {
			case KindGap:
				if gapSeq != 0 {
					t.Fatal("two gaps")
				}
				gapSeq = rec.Seq
				if gap, err = DecodeGap(rec.Payload); err != nil {
					t.Fatal(err)
				}
			case KindHook:
				gotHooks++
			case KindOutput:
				outBytes += len(rec.Payload)
			}
		}
		if gotHooks != hooks {
			t.Fatalf("hooks %d want %d", gotHooks, hooks)
		}
		if gap.Reason != GapRetention || gapSeq != gap.To || outBytes < 1500 {
			t.Fatalf("gap %+v at %d, output kept %d", gap, gapSeq, outBytes)
		}
		for seq := uint64(1); seq <= total; seq++ {
			if !seen[seq] && (seq < gap.From || seq > gap.To || seq%10 == 0) {
				t.Fatalf("seq %d missing outside the gap %+v", seq, gap)
			}
		}
		r2, err := s.Read(gap.To + 1)
		if err != nil {
			t.Fatal(err)
		}
		defer r2.Close()
		if rec, err := r2.Next(); err != nil || rec.Kind == KindGap {
			t.Fatalf("read after gap: %v %v", rec.Kind, err)
		}
		return gap.To
	}
	to := check(s)
	if err := s.Close(); err != nil {
		t.Fatal(err)
	}
	s, err = OpenSession(dir, opt)
	if err != nil {
		t.Fatal(err)
	}
	defer s.Close()
	if got := check(s); got != to {
		t.Fatalf("gap moved across restart: %d to %d", to, got)
	}
	if err := s.Remove(); err != nil {
		t.Fatal(err)
	}
	if _, err := os.Stat(dir); !errors.Is(err, fs.ErrNotExist) {
		t.Fatalf("journal left behind: %v", err)
	}
}

type diskFS struct {
	FS
	full atomic.Bool
}

type diskFile struct {
	File
	d *diskFS
}

func (d *diskFS) OpenFile(name string, flag int, perm fs.FileMode) (File, error) {
	f, err := d.FS.OpenFile(name, flag, perm)
	if err != nil {
		return nil, err
	}
	return &diskFile{File: f, d: d}, nil
}

// Write lands half the bytes before failing, as a real full disk does.
func (f *diskFile) Write(b []byte) (int, error) {
	if f.d.full.Load() {
		n, _ := f.File.Write(b[:len(b)/2])
		return n, &fs.PathError{Op: "write", Path: "journal", Err: syscall.ENOSPC}
	}
	return f.File.Write(b)
}

func readAll(t *testing.T, s *Session) []Record {
	t.Helper()
	r, err := s.Read(1)
	if err != nil {
		t.Fatal(err)
	}
	defer r.Close()
	var got []Record
	for {
		rec, err := r.Next()
		if errors.Is(err, io.EOF) {
			return got
		}
		if err != nil {
			t.Fatal(err)
		}
		got = append(got, rec)
	}
}

// A full disk blocks the writer without losing the record or leaving a torn half behind; a
// writer abandoned by its context is announced by gap{disk} before the next record.
func TestDiskFullPause(t *testing.T) {
	dir := t.TempDir()
	dfs := &diskFS{FS: OS}
	pauses := make(chan bool, 8)
	opt := SessionOptions{FS: dfs, SyncInterval: -1, RetryInitial: 2 * time.Millisecond, RetryMax: 10 * time.Millisecond,
		OnPause: func(p bool) { pauses <- p }}
	s, err := OpenSession(dir, opt)
	if err != nil {
		t.Fatal(err)
	}
	ctx := context.Background()
	if _, err := s.AppendWait(ctx, KindOutput, []byte("first")); err != nil {
		t.Fatal(err)
	}
	dfs.full.Store(true)
	done := make(chan error, 1)
	go func() { _, err := s.AppendWait(ctx, KindOutput, []byte("second record")); done <- err }()
	if !<-pauses {
		t.Fatal("want pause")
	}
	select {
	case err := <-done:
		t.Fatalf("returned while the disk is full: %v", err)
	case <-time.After(50 * time.Millisecond):
	}
	dfs.full.Store(false)
	if err := <-done; err != nil {
		t.Fatal(err)
	}
	if <-pauses {
		t.Fatal("want resume")
	}

	dfs.full.Store(true)
	cctx, cancel := context.WithCancel(ctx)
	errc := make(chan error, 1)
	go func() { _, err := s.AppendWait(cctx, KindOutput, []byte("dropped")); errc <- err }()
	<-pauses
	cancel()
	if err := <-errc; !errors.Is(err, context.Canceled) {
		t.Fatalf("got %v", err)
	}
	<-pauses
	dfs.full.Store(false)
	if _, err := s.Append(KindHook, []byte("after")); err != nil {
		t.Fatal(err)
	}
	got := readAll(t, s)
	if err := s.Close(); err != nil {
		t.Fatal(err)
	}
	var texts []string
	for _, r := range got {
		if r.Kind == KindGap {
			g, _ := DecodeGap(r.Payload)
			texts = append(texts, fmt.Sprintf("gap:%s:%d", g.Reason, g.Bytes))
		} else {
			texts = append(texts, string(r.Payload))
		}
		if r.Seq != uint64(len(texts)) {
			t.Fatalf("seq %d at position %d", r.Seq, len(texts))
		}
	}
	want := []string{"first", "second record", "gap:disk:7", "after"}
	if fmt.Sprint(texts) != fmt.Sprint(want) {
		t.Fatalf("got %v want %v", texts, want)
	}
	s, err = OpenSession(dir, SessionOptions{SyncInterval: -1})
	if err != nil {
		t.Fatal(err)
	}
	defer s.Close()
	if rec := s.Recovery(); rec.Output.TruncatedBytes != 0 || rec.Events.TruncatedBytes != 0 {
		t.Fatalf("torn halves left behind: %+v", rec)
	}
}
