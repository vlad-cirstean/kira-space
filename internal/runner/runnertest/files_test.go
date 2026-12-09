package runnertest

import (
	"bufio"
	"bytes"
	"context"
	"errors"
	"fmt"
	"io"
	"math/rand/v2"
	"os"
	"path/filepath"
	"slices"
	"sync"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
)

// filesFixture is an in-process daemon, a connected client and an empty task folder.
func filesFixture(t *testing.T) (*client.Files, string, *client.Client) {
	t.Helper()
	Leaks(t)
	state := t.TempDir()
	InProcess(t, state, nil)
	c := NewClient(t, Unix(state), &MemStore{}, nil)
	if _, err := c.Wait(t.Context()); err != nil {
		t.Fatal(err)
	}
	root := filepath.Join(t.TempDir(), "task")
	return c.Files(root), root, c
}

func payload(r *rand.Rand, n int) []byte {
	b := make([]byte, n)
	for i := range b {
		b[i] = byte(r.IntN(256))
	}
	return b
}

func wantCode(t *testing.T, err error, code string) {
	t.Helper()
	var pe *proto.Error
	if !errors.As(err, &pe) || pe.Code != code {
		t.Fatalf("got %v, want runner error %s", err, code)
	}
}

// A streamed upload goes past the default read cap (a repository bundle), and a short or small one
// still round-trips; the same size sent as plain chunks keeps the cap.
func TestFilesWriteStreamPastCap(t *testing.T) {
	f, root, _ := filesFixture(t)
	ctx := t.Context()
	small := payload(NewRand(2), proto.FileChunk+5)
	if _, err := f.WriteStream(ctx, "small.bin", bytes.NewReader(small), int64(len(small))); err != nil {
		t.Fatal(err)
	}
	if disk, err := os.ReadFile(filepath.Join(root, "small.bin")); err != nil || !bytes.Equal(disk, small) {
		t.Fatalf("small stream: %v", err)
	}
	const big = 65 << 20 // past fileservice.DefaultMaxRead
	zero := io.LimitReader(zeroReader{}, big)
	if _, err := f.WriteStream(ctx, "big.bin", zero, big); err != nil {
		t.Fatalf("a streamed upload past the default cap: %v", err)
	}
	if st, err := os.Stat(filepath.Join(root, "big.bin")); err != nil || st.Size() != big {
		t.Fatalf("big file on disk: %v, %v", st, err)
	}
	if _, err := f.WriteStream(ctx, "short.bin", io.LimitReader(zeroReader{}, big-1), big); err == nil {
		t.Fatal("a stream shorter than its size committed a file")
	}
	if _, err := os.Stat(filepath.Join(root, "short.bin")); err == nil {
		t.Fatal("a short upload left a file")
	}
}

type zeroReader struct{}

func (zeroReader) Read(b []byte) (int, error) { clear(b); return len(b), nil }

// Chunk boundaries are the hard part: sizes around one chunk, and several, must round-trip exactly,
// and a conditional write must see the version the runner computed.
func TestFilesRoundTrip(t *testing.T) {
	f, root, _ := filesFixture(t)
	ctx := t.Context()
	r := NewRand(1)
	for _, n := range []int{0, 1, proto.FileChunk - 1, proto.FileChunk, proto.FileChunk + 1, 3*proto.FileChunk + 17} {
		data := payload(r, n)
		info, err := f.Write(ctx, "d/blob.bin", data, nil)
		if err != nil {
			t.Fatalf("write %d: %v", n, err)
		}
		got, ri, err := f.Read(ctx, "d/blob.bin", 0)
		if err != nil || !bytes.Equal(got, data) || ri.Version != info.Version || ri.Size != int64(n) {
			t.Fatalf("read %d: err %v, equal %v, version %q want %q", n, err, bytes.Equal(got, data), ri.Version, info.Version)
		}
		if disk, err := os.ReadFile(filepath.Join(root, "d", "blob.bin")); err != nil || !bytes.Equal(disk, data) {
			t.Fatalf("on disk %d: %v", n, err)
		}
	}
	// Absent, stale and current versions.
	empty, stale := "", "1-1"
	if _, err := f.Write(ctx, "d/blob.bin", []byte("x"), &empty); err == nil {
		t.Fatal("write requiring absence replaced a file")
	} else {
		wantCode(t, err, proto.CodeVersion)
	}
	if _, err := f.Write(ctx, "d/blob.bin", []byte("x"), &stale); err == nil {
		t.Fatal("write with a stale version succeeded")
	}
	cur, _ := f.Stat(ctx, "d/blob.bin")
	if _, err := f.Write(ctx, "d/blob.bin", []byte("y"), &cur.Version); err != nil {
		t.Fatalf("write at the current version: %v", err)
	}
	// A cap below the size refuses the read.
	_, _, err := f.Read(ctx, "d/blob.bin", 0)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := f.Write(ctx, "big", payload(r, 100), nil); err != nil {
		t.Fatal(err)
	}
	_, _, err = f.Read(ctx, "big", 10)
	wantCode(t, err, proto.CodeTooLarge)
}

// Paths and links: every escape is refused at the runner even though the desktop checks first.
func TestFilesRefusals(t *testing.T) {
	f, root, c := filesFixture(t)
	ctx := t.Context()
	for _, rel := range []string{"ok.txt", "orig.txt"} {
		if _, err := f.Write(ctx, rel, []byte("ok"), nil); err != nil {
			t.Fatal(err)
		}
	}
	outside := filepath.Join(t.TempDir(), "secret")
	if err := os.WriteFile(outside, []byte("s"), 0o600); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink(outside, filepath.Join(root, "link")); err != nil {
		t.Fatal(err)
	}
	if err := os.Link(filepath.Join(root, "orig.txt"), filepath.Join(root, "hard")); err != nil {
		t.Fatal(err)
	}
	for _, bad := range []string{"../x", "/etc/passwd", "a//b", "./a", ""} {
		_, err := f.Stat(ctx, bad)
		wantCode(t, err, proto.CodeInvalidPath)
	}
	for _, rel := range []string{"link", "hard"} {
		_, _, err := f.Read(ctx, rel, 0)
		wantCode(t, err, proto.CodeUnsafe)
		if _, err := f.Write(ctx, rel, []byte("w"), nil); err == nil {
			t.Fatalf("write through %s succeeded", rel)
		}
	}
	if b, _ := os.ReadFile(outside); string(b) != "s" {
		t.Fatalf("a link let a write escape the root: %q", b)
	}
	entries, over, err := f.List(ctx, 3, 0)
	if err != nil || over {
		t.Fatal(err, over)
	}
	refused := map[string]string{}
	for _, e := range entries {
		refused[e.Rel] = e.Refused
	}
	if refused["link"] == "" || refused["hard"] == "" || refused["ok.txt"] != "" {
		t.Fatalf("list refusals: %v", refused)
	}
	wantCode(t, c.Files("relative/root").Remove(ctx, "x"), proto.CodeInvalidPath)
	wantCode(t, f.Remove(ctx, "missing"), proto.CodeNotExist)
}

func TestFilesListRenameRemove(t *testing.T) {
	f, _, _ := filesFixture(t)
	ctx := t.Context()
	for _, rel := range []string{"a.md", "dir/b.md", "dir/deep/c.md"} {
		if _, err := f.Write(ctx, rel, []byte(rel), nil); err != nil {
			t.Fatal(err)
		}
	}
	rels := func(depth, maxFiles int) ([]string, bool) {
		es, over, err := f.List(ctx, depth, maxFiles)
		if err != nil {
			t.Fatal(err)
		}
		var out []string
		for _, e := range es {
			out = append(out, e.Rel)
		}
		return out, over
	}
	got, over := rels(2, 0)
	if want := []string{"a.md", "dir/b.md", "dir/deep"}; !equal(got, want) || over {
		t.Fatalf("depth 2: %v over %v, want %v", got, over, want)
	}
	if got, over := rels(3, 2); len(got) != 2 || !over {
		t.Fatalf("cap 2: %v over %v", got, over)
	}
	wantCode(t, f.Rename(ctx, "a.md", "dir/b.md"), proto.CodeExist)
	if err := f.Rename(ctx, "dir", "moved"); err != nil {
		t.Fatal(err)
	}
	if _, err := f.Stat(ctx, "moved/deep/c.md"); err != nil {
		t.Fatal(err)
	}
	if err := f.Remove(ctx, "moved"); err != nil {
		t.Fatal(err)
	}
	if got, _ := rels(3, 0); !equal(got, []string{"a.md"}) {
		t.Fatalf("after remove: %v", got)
	}
}

func equal(a, b []string) bool {
	if len(a) != len(b) {
		return false
	}
	for i := range a {
		if a[i] != b[i] {
			return false
		}
	}
	return true
}

// A reader that races a writer swapping a multi-chunk file sees one whole version or the named
// error, never a mix of two.
func TestFilesReadDuringWrite(t *testing.T) {
	f, _, _ := filesFixture(t)
	ctx, cancel := context.WithTimeout(t.Context(), 60*time.Second)
	defer cancel()
	r := NewRand(2)
	a, b := payload(r, 3*proto.FileChunk+5), payload(r, 3*proto.FileChunk+5)
	if _, err := f.Write(ctx, "swap", a, nil); err != nil {
		t.Fatal(err)
	}
	var wg sync.WaitGroup
	stop := make(chan struct{})
	wg.Add(1)
	go func() {
		defer wg.Done()
		for i := 0; ; i++ {
			select {
			case <-stop:
				return
			default:
			}
			d := a
			if i%2 == 0 {
				d = b
			}
			if _, err := f.Write(ctx, "swap", d, nil); err != nil {
				return
			}
		}
	}()
	moved := 0
	for range 8 {
		got, _, err := f.Read(ctx, "swap", 0)
		switch {
		case errors.Is(err, client.ErrFileMoved):
			moved++
		case err != nil:
			t.Fatal(err)
		case !bytes.Equal(got, a) && !bytes.Equal(got, b):
			t.Fatal("read returned a mix of two versions")
		}
	}
	close(stop)
	wg.Wait()
	t.Logf("reads that gave up: %d of 8", moved)
}

// Watch batches a burst into few frames, names every path, and its daemon goroutine ends with the
// stream (Leaks).
func TestFilesWatchCoalesces(t *testing.T) {
	f, root, _ := filesFixture(t)
	ctx := t.Context()
	if err := os.MkdirAll(filepath.Join(root, "notes"), 0o755); err != nil {
		t.Fatal(err)
	}
	ws, err := f.Changes(ctx, 3)
	if err != nil {
		t.Fatal(err)
	}
	const n = 40
	want := map[string]bool{}
	for i := range n {
		rel := filepath.Join("notes", string(rune('a'+i%26))+string(rune('a'+i/26))+".md")
		want[filepath.ToSlash(rel)] = true
		if err := os.WriteFile(filepath.Join(root, rel), []byte("x"), 0o644); err != nil {
			t.Fatal(err)
		}
	}
	frames := 0
	deadline := time.AfterFunc(10*time.Second, func() { _ = ws.Close() })
	defer deadline.Stop()
	for len(want) > 0 {
		ch, err := ws.Next()
		if err != nil {
			t.Fatalf("watch ended with %d paths unseen: %v", len(want), err)
		}
		frames++
		for _, p := range ch.Paths {
			delete(want, p)
		}
	}
	if frames >= n {
		t.Fatalf("%d frames for %d writes: nothing coalesced", frames, n)
	}
	_ = ws.Close()
}

// Link faults during chunked writes: whichever way a write ends, the file is a whole old or a whole
// new version, no temp file outlives the link, and a version-checked writer never loses an
// update made by someone else (an agent writing the same folder directly).
func TestChaosFiles(t *testing.T) {
	fired := 0
	defer func() {
		if fired == 0 && len(Seeds(t)) > 1 {
			t.Error("no link fault fired in any seed")
		}
	}()
	Some(t, 8, func(t *testing.T, r *rand.Rand) {
		Leaks(t)
		pr := NewRand(r.Uint64()) // r is the fault plan's: a second goroutine draws from it
		state := t.TempDir()
		InProcess(t, state, nil)
		ft := Faulty(Unix(state), r, 3, 0, KindCut, KindTruncate, KindHalfClose)
		c := NewClient(t, ft, &MemStore{}, nil)
		root := filepath.Join(t.TempDir(), "task")
		f := c.Files(root)
		ctx, cancel := context.WithTimeout(t.Context(), 60*time.Second)
		defer cancel()
		first := payload(pr, 1000)
		all := [][]byte{first}
		if err := os.MkdirAll(root, 0o755); err != nil {
			t.Fatal(err)
		}
		if err := os.WriteFile(filepath.Join(root, "f.bin"), first, 0o644); err != nil {
			t.Fatal(err)
		}
		for round := range 4 {
			next := payload(pr, 2*proto.FileChunk+pr.IntN(proto.FileChunk))
			if _, err := c.Wait(ctx); err != nil {
				t.Fatal(err)
			}
			info, err := f.Stat(ctx, "f.bin")
			if err != nil {
				continue // link cut under the stat; the round's write is skipped
			}
			all = append(all, next)
			_, err = f.Write(ctx, "f.bin", next, &info.Version)
			disk, rerr := os.ReadFile(filepath.Join(root, "f.bin"))
			if rerr != nil {
				t.Fatal(rerr)
			}
			if err == nil && !bytes.Equal(disk, next) {
				t.Fatalf("round %d: write acknowledged but the file differs", round)
			}
			// A write cut by the link may still land: its last chunk can commit after the error
			// returned. Either way the file is one whole payload this test produced.
			if !slices.ContainsFunc(all, func(p []byte) bool { return bytes.Equal(p, disk) }) {
				t.Fatalf("round %d: file is none of the written versions (%d bytes): %v", round, len(disk), err)
			}
			// An agent edits the file directly; the next write at the old version must conflict.
			agent := payload(pr, 64)
			all = append(all, agent)
			if err := os.WriteFile(filepath.Join(root, "f.bin"), agent, 0o644); err != nil {
				t.Fatal(err)
			}
			if _, werr := f.Write(ctx, "f.bin", []byte("late"), &info.Version); werr == nil {
				t.Fatalf("round %d: write at a stale version replaced the agent's edit", round)
			}
		}
		fired += ft.Fired()
		t.Logf("fired=%d dials=%d", ft.Fired(), ft.Dials())
		WaitFor(t, 10*time.Second, "temp files gone after the link ends", func() bool {
			ents, _ := os.ReadDir(root)
			return len(ents) == 1
		})
		disk, _ := os.ReadFile(filepath.Join(root, "f.bin"))
		if got, _, err := f.Read(ctx, "f.bin", 0); err == nil && !bytes.Equal(got, disk) {
			t.Fatal("final read differs from the file")
		}
	})
}

// A chunked write checks its condition again at the last chunk: an agent that wrote the file
// between the first and the last chunk wins, and the upload leaves nothing behind.
func TestFilesChunkedRecheck(t *testing.T) {
	Leaks(t)
	state := t.TempDir()
	InProcess(t, state, nil)
	link, err := Unix(state).Dial(t.Context())
	if err != nil {
		t.Fatal(err)
	}
	if _, err := proto.ClientHandshake(t.Context(), link, proto.Hello{Proto: proto.CurrentProto, MinProto: proto.CurrentProto}); err != nil {
		t.Fatal(err)
	}
	mux, err := proto.NewClientSession(link)
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = mux.Close() })
	st, err := mux.OpenStream()
	if err != nil {
		t.Fatal(err)
	}
	br := bufio.NewReader(st)
	send := func(m *proto.FileWrite) proto.Message {
		t.Helper()
		if err := proto.WriteFrame(st, m); err != nil {
			t.Fatal(err)
		}
		reply, err := proto.ReadFrame(br)
		if err != nil {
			t.Fatal(err)
		}
		return reply
	}
	root := filepath.Join(t.TempDir(), "task")
	if err := os.MkdirAll(root, 0o755); err != nil {
		t.Fatal(err)
	}
	target := filepath.Join(root, "f.txt")
	if err := os.WriteFile(target, []byte("v1"), 0o644); err != nil {
		t.Fatal(err)
	}
	fi, _ := os.Stat(target)
	version := fmt.Sprintf("%d-%d", fi.Size(), fi.ModTime().UnixNano())
	base := proto.FileWrite{Root: root, Path: "f.txt", Upload: "u1", IfSet: true, IfVersion: version}
	first := base
	first.Data = []byte("new ")
	if _, ok := send(&first).(*proto.FileDone); !ok {
		t.Fatal("first chunk not accepted")
	}
	if err := os.WriteFile(target, []byte("agent edit"), 0o644); err != nil {
		t.Fatal(err)
	}
	last := base
	last.Data, last.Offset, last.Last = []byte("version"), 4, true
	e, ok := send(&last).(*proto.Error)
	if !ok || e.Code != proto.CodeVersion {
		t.Fatalf("last chunk after an agent write: %+v", e)
	}
	if b, _ := os.ReadFile(target); string(b) != "agent edit" {
		t.Fatalf("the upload replaced the agent's file: %q", b)
	}
	if ents, _ := os.ReadDir(root); len(ents) != 1 {
		t.Fatalf("temp file left behind: %v", ents)
	}
}
