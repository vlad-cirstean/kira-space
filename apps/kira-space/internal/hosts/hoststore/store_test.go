package hoststore

import (
	"bytes"
	"context"
	"crypto/sha256"
	"errors"
	"fmt"
	"math/rand/v2"
	"os"
	"path/filepath"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/internal/runner/client"
	"github.com/kirathecat/kira-studio/internal/runner/daemon"
	"github.com/kirathecat/kira-studio/internal/runner/proto"
	"github.com/kirathecat/kira-studio/internal/runner/runnertest"
	"github.com/kirathecat/kira-studio/internal/runner/transport"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
)

type fixture struct {
	st    *Store
	root  string
	state string
	srv   *daemon.Server
	c     *client.Client
}

func newFixture(t *testing.T, tr func(state string) transport.Transport) *fixture {
	t.Helper()
	runnertest.Leaks(t)
	state := t.TempDir()
	srv := runnertest.InProcess(t, state, nil)
	var link transport.Transport = runnertest.Unix(state)
	if tr != nil {
		link = tr(state)
	}
	c := runnertest.NewClient(t, link, &runnertest.MemStore{}, nil)
	root := filepath.Join(t.TempDir(), "task")
	st, err := New(Config{Client: c, Root: root, Cache: filepath.Join(t.TempDir(), "cache"), ScanEvery: 50 * time.Millisecond})
	if err != nil {
		t.Fatal(err)
	}
	if _, err := c.Wait(t.Context()); err != nil {
		t.Fatal(err)
	}
	return &fixture{st: st, root: root, state: state, srv: srv, c: c}
}

// kind maps an error onto the sentinel the store contract names, "" for none.
func kind(err error) string {
	for _, s := range []error{store.ErrNotExist, store.ErrExist, store.ErrInvalidPath, store.ErrUnsafe, store.ErrTooLarge,
		store.ErrTooManyFiles, store.ErrConflict, store.ErrUnavailable} {
		if errors.Is(err, s) {
			return s.Error()
		}
	}
	if err != nil {
		return "other: " + err.Error()
	}
	return ""
}

// scenario drives s through the store contract and records every result as text. Versions differ
// between folders (they hold mtimes), so a result keeps sizes, kinds and names only.
func scenario(t *testing.T, s store.Store, root string) []string {
	t.Helper()
	ctx := t.Context()
	var out []string
	rec := func(parts ...any) {
		line := ""
		for _, p := range parts {
			switch v := p.(type) {
			case error:
				line += "[" + kind(v) + "]"
			case nil:
				line += "[ok]"
			default:
				line += fmt.Sprint(v) + " "
			}
		}
		out = append(out, line)
	}
	target := filepath.Join(t.TempDir(), "target")
	if err := os.WriteFile(target, []byte("t"), 0o644); err != nil {
		t.Fatal(err)
	}
	if err := os.MkdirAll(root, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink(target, filepath.Join(root, "link")); err != nil {
		t.Fatal(err)
	}
	empty, stale := store.Version(""), store.Version("1-1")
	big := bytes.Repeat([]byte("0123456789abcdef"), 100_000) // 1.6 MB: several chunks
	i1, err := s.WriteAtomic(ctx, "notes/a.md", []byte("one"), &empty)
	rec("create", i1.Size, err)
	_, err = s.WriteAtomic(ctx, "notes/a.md", []byte("two"), &empty)
	rec("create again", err)
	_, err = s.WriteAtomic(ctx, "notes/a.md", []byte("two"), &stale)
	rec("stale", err)
	i2, err := s.WriteAtomic(ctx, "notes/a.md", []byte("three"), &i1.Version)
	rec("at version", i2.Size, err)
	_, err = s.WriteAtomic(ctx, "big.bin", big, nil)
	rec("big", err)
	_, err = s.WriteAtomic(ctx, "../x", []byte("x"), nil)
	rec("escape", err)
	_, err = s.WriteAtomic(ctx, "link", []byte("x"), nil)
	rec("through link", err)
	a, ai, err := s.Read(ctx, "notes/a.md", 0)
	rec("read", string(a), ai.Size, ai.Dir, ai.Stale, err)
	b, _, err := s.Read(ctx, "big.bin", 0)
	rec("read big", bytes.Equal(b, big), err)
	_, _, err = s.Read(ctx, "big.bin", 10)
	rec("read over cap", err)
	_, _, err = s.Read(ctx, "missing", 0)
	rec("read missing", err)
	_, _, err = s.Read(ctx, "link", 0)
	rec("read link", err)
	di, err := s.Stat(ctx, "notes")
	rec("stat dir", di.Dir, err)
	for _, opt := range []store.ListOptions{{MaxDepth: 1}, {MaxDepth: 2}, {MaxDepth: 3, MaxFiles: 2}} {
		es, err := s.List(ctx, opt)
		for _, e := range es {
			rec("list", opt.MaxDepth, e.Rel, e.Size, e.Dir, e.Refused)
		}
		rec("list end", opt.MaxDepth, err)
	}
	rec("rename dir", s.Rename(ctx, "notes", "moved"))
	rec("rename onto file", s.Rename(ctx, "moved/a.md", "big.bin"))
	rec("rename missing", s.Rename(ctx, "nothing", "x"))
	rec("remove dir", s.Remove(ctx, "moved"))
	rec("remove again", s.Remove(ctx, "moved"))
	_, err = s.Stat(ctx, "moved/a.md")
	rec("stat removed", err)
	return out
}

func TestStoreMatchesLocal(t *testing.T) {
	f := newFixture(t, nil)
	localRoot := filepath.Join(t.TempDir(), "local")
	local, err := store.NewLocal(localRoot)
	if err != nil {
		t.Fatal(err)
	}
	got, want := scenario(t, f.st, f.root), scenario(t, local, localRoot)
	if len(got) != len(want) {
		t.Fatalf("%d results, local gave %d", len(got), len(want))
	}
	for i := range want {
		if got[i] != want[i] {
			t.Errorf("step %d: host store %q, local %q", i, got[i], want[i])
		}
	}
}

// restart brings a stopped daemon back on the same state dir, so the client's redial finds it.
func (f *fixture) restart(t *testing.T) {
	t.Helper()
	srv, err := daemon.Start(daemon.ServerConfig{State: f.state, Version: "chaos"})
	if err != nil {
		t.Fatal(err)
	}
	t.Cleanup(func() { _ = srv.Close() })
	f.srv = srv
}

func waitState(t *testing.T, c *client.Client, want client.State) {
	t.Helper()
	runnertest.WaitFor(t, 10*time.Second, "client state "+want.String(), func() bool {
		st, _ := c.State()
		return st == want
	})
}

// waitDown waits for the link to be gone, reconnecting or already offline.
func waitDown(t *testing.T, c *client.Client) {
	t.Helper()
	runnertest.WaitFor(t, 10*time.Second, "link down", func() bool {
		st, _ := c.State()
		return st == client.StateReconnecting || st == client.StateOffline
	})
}

// Offline the store serves what it last saw, marked Stale, refuses writes, and says so for what it
// never saw; back online it serves live data again.
func TestStoreOffline(t *testing.T) {
	f := newFixture(t, nil)
	ctx := t.Context()
	small := []byte("cached bytes")
	if _, err := f.st.WriteAtomic(ctx, "notes/a.md", small, nil); err != nil {
		t.Fatal(err)
	}
	if _, err := f.st.WriteAtomic(ctx, "other.md", []byte("x"), nil); err != nil {
		t.Fatal(err)
	}
	// A file only the agent wrote: listed, never read.
	if err := os.WriteFile(filepath.Join(f.root, "agent.md"), []byte("agent"), 0o644); err != nil {
		t.Fatal(err)
	}
	if _, err := f.st.List(ctx, store.ListOptions{MaxDepth: 3}); err != nil {
		t.Fatal(err)
	}
	live, _ := f.st.Stat(ctx, "notes/a.md")
	if live.Stale {
		t.Fatal("a live stat is stale")
	}

	if err := f.srv.Close(); err != nil {
		t.Fatal(err)
	}
	waitDown(t, f.c)

	data, info, err := f.st.Read(ctx, "notes/a.md", 0)
	if err != nil || !bytes.Equal(data, small) || !info.Stale || info.Version != live.Version {
		t.Fatalf("offline read: %q %+v %v", data, info, err)
	}
	if st, err := f.st.Stat(ctx, "notes/a.md"); err != nil || !st.Stale {
		t.Fatalf("offline stat: %+v %v", st, err)
	}
	if _, _, err := f.st.Read(ctx, "agent.md", 0); !errors.Is(err, store.ErrUnavailable) {
		t.Fatalf("a file never read must be unavailable offline, got %v", err)
	}
	if _, _, err := f.st.Read(ctx, "notes/a.md", 3); !errors.Is(err, store.ErrTooLarge) {
		t.Fatalf("cap on a cached read: %v", err)
	}
	es, err := f.st.List(ctx, store.ListOptions{MaxDepth: 3})
	if err != nil || len(es) != 3 || !es[0].Stale {
		t.Fatalf("offline list: %+v %v", es, err)
	}
	for name, op := range map[string]func() error{
		"write":  func() error { _, err := f.st.WriteAtomic(ctx, "notes/a.md", []byte("w"), nil); return err },
		"remove": func() error { return f.st.Remove(ctx, "other.md") },
		"rename": func() error { return f.st.Rename(ctx, "other.md", "o2.md") },
	} {
		if err := op(); !errors.Is(err, store.ErrUnavailable) {
			t.Fatalf("offline %s: %v", name, err)
		}
	}
	if disk, _ := os.ReadFile(filepath.Join(f.root, "notes/a.md")); !bytes.Equal(disk, small) {
		t.Fatal("a refused write changed the file")
	}

	// A new store over the same cache, as after a desktop restart, serves the same copy.
	again, err := New(Config{Client: f.c, Root: f.root, Cache: f.st.cfg.Cache})
	if err != nil {
		t.Fatal(err)
	}
	if data, _, err := again.Read(ctx, "notes/a.md", 0); err != nil || !bytes.Equal(data, small) {
		t.Fatalf("read from a reopened cache: %q %v", data, err)
	}

	f.restart(t)
	waitState(t, f.c, client.StateConnected)
	if err := os.WriteFile(filepath.Join(f.root, "notes/a.md"), []byte("newer"), 0o644); err != nil {
		t.Fatal(err)
	}
	data, info, err = f.st.Read(ctx, "notes/a.md", 0)
	if err != nil || string(data) != "newer" || info.Stale {
		t.Fatalf("back online: %q %+v %v", data, info, err)
	}
	if _, err := f.st.WriteAtomic(ctx, "notes/a.md", []byte("w"), &info.Version); err != nil {
		t.Fatalf("write after reconnect: %v", err)
	}
}

// changes collects what Watch emits.
type changes struct {
	ch   chan Change
	seen map[string]bool
}

func (f *fixture) watch(t *testing.T, depth int, scan bool) *changes {
	t.Helper()
	c := &changes{ch: make(chan Change, 64), seen: map[string]bool{}}
	ctx, cancel := context.WithCancel(t.Context())
	done := make(chan struct{})
	go func() {
		defer close(done)
		if scan {
			f.st.scan(ctx, depth, func(ch Change) { c.ch <- ch })
			return
		}
		_ = f.st.Follow(ctx, depth, func(ch Change) { c.ch <- ch })
	}()
	t.Cleanup(func() { cancel(); <-done })
	return c
}

// expect waits until every wanted path has been reported since the last expect, in any batch;
// "" waits for a Rescan.
func (c *changes) expect(t *testing.T, want ...string) {
	t.Helper()
	deadline := time.After(10 * time.Second)
	for {
		missing := 0
		for _, w := range want {
			if !c.seen[w] {
				missing++
			}
		}
		if missing == 0 {
			break
		}
		select {
		case ch := <-c.ch:
			if ch.Rescan {
				c.seen[""] = true
			}
			for _, p := range ch.Paths {
				c.seen[p] = true
			}
		case <-deadline:
			t.Fatalf("no change for %q (saw %v)", want, c.seen)
		}
	}
	clear(c.seen)
}

// Watch, and the listing scan that replaces it when the runner cannot watch, report an agent's
// edits and keep the offline copy current: the new bytes are readable with the runner gone.
func TestStoreWatchKeepsCache(t *testing.T) {
	for _, mode := range []string{"watch", "scan"} {
		t.Run(mode, func(t *testing.T) {
			f := newFixture(t, nil)
			if err := os.MkdirAll(filepath.Join(f.root, "notes"), 0o755); err != nil {
				t.Fatal(err)
			}
			if err := os.WriteFile(filepath.Join(f.root, "notes/a.md"), []byte("v1"), 0o644); err != nil {
				t.Fatal(err)
			}
			ch := f.watch(t, 3, mode == "scan")
			ch.expect(t, "")
			if err := os.WriteFile(filepath.Join(f.root, "notes/a.md"), []byte("agent v2"), 0o644); err != nil {
				t.Fatal(err)
			}
			if err := os.WriteFile(filepath.Join(f.root, "notes/b.md"), []byte("agent new"), 0o644); err != nil {
				t.Fatal(err)
			}
			ch.expect(t, "notes/a.md", "notes/b.md")
			if err := os.Remove(filepath.Join(f.root, "notes/a.md")); err != nil {
				t.Fatal(err)
			}
			ch.expect(t, "notes/a.md")

			if err := f.srv.Close(); err != nil {
				t.Fatal(err)
			}
			waitDown(t, f.c)
			data, info, err := f.st.Read(t.Context(), "notes/b.md", 0)
			if err != nil || string(data) != "agent new" || !info.Stale {
				t.Fatalf("offline read of a watched file: %q %+v %v", data, info, err)
			}
			if _, err := f.st.Stat(t.Context(), "notes/a.md"); !errors.Is(err, store.ErrUnavailable) {
				t.Fatalf("a removed file stayed cached: %v", err)
			}
		})
	}
}

// The watch survives the link: after the runner restarts it resubscribes and says Rescan, and
// changes made while it was away show in the cache.
func TestStoreWatchResubscribes(t *testing.T) {
	f := newFixture(t, nil)
	if err := os.MkdirAll(f.root, 0o755); err != nil {
		t.Fatal(err)
	}
	ch := f.watch(t, 3, false)
	ch.expect(t, "")
	if err := f.srv.Close(); err != nil {
		t.Fatal(err)
	}
	waitDown(t, f.c)
	if err := os.WriteFile(filepath.Join(f.root, "while-away.md"), []byte("away"), 0o644); err != nil {
		t.Fatal(err)
	}
	f.restart(t)
	ch.expect(t, "")
	if err := os.WriteFile(filepath.Join(f.root, "after.md"), []byte("after"), 0o644); err != nil {
		t.Fatal(err)
	}
	ch.expect(t, "after.md")
	data, info, err := f.st.Read(t.Context(), "while-away.md", 0)
	if err != nil || string(data) != "away" || info.Stale {
		t.Fatalf("read after resubscribe: %q %+v %v", data, info, err)
	}
}

// selfCheck builds a payload whose last 32 bytes are the hash of the rest, so a torn or mixed copy
// is detectable.
func selfCheck(r *rand.Rand, n int) []byte {
	b := make([]byte, 0, n+sha256.Size)
	for range n {
		b = append(b, byte(r.IntN(256)))
	}
	sum := sha256.Sum256(b)
	return append(b, sum[:]...)
}

func intact(b []byte) bool {
	if len(b) < 32 {
		return false
	}
	sum := sha256.Sum256(b[:len(b)-32])
	return bytes.Equal(sum[:], b[len(b)-32:])
}

// Writes over a flaky link: a write ends as success, a conflict or ErrUnavailable, never as a
// torn file; every read, live or stale, returns an intact payload; and a stale read is never
// newer than what the host holds.
func TestStoreFaults(t *testing.T) {
	runnertest.Some(t, 8, func(t *testing.T, r *rand.Rand) {
		pr := runnertest.NewRand(r.Uint64())
		f := newFixture(t, func(state string) transport.Transport {
			return runnertest.Faulty(runnertest.Unix(state), r, 3, 0, runnertest.KindCut, runnertest.KindTruncate, runnertest.KindHalfClose)
		})
		ctx, cancel := context.WithTimeout(t.Context(), 60*time.Second)
		defer cancel()
		ver := store.Version("")
		known := &ver
		for range 8 {
			data := selfCheck(pr, 1000+pr.IntN(2*proto.FileChunk))
			info, err := f.st.WriteAtomic(ctx, "doc.bin", data, known)
			switch {
			case err == nil:
				known = &info.Version
			case errors.Is(err, store.ErrUnavailable), errors.Is(err, store.ErrConflict):
				// Outcome unknown or version old: learn the truth before the next write.
				if _, err := f.c.Wait(ctx); err != nil {
					t.Fatal(err)
				}
				if cur, serr := f.st.Stat(ctx, "doc.bin"); serr == nil && !cur.Stale {
					known = &cur.Version
				}
			default:
				t.Fatalf("write failed with %v", err)
			}
			if got, _, err := f.st.Read(ctx, "doc.bin", 0); err == nil && !intact(got) {
				t.Fatal("a read returned a torn or mixed file")
			}
			if disk, err := os.ReadFile(filepath.Join(f.root, "doc.bin")); err == nil && !intact(disk) {
				t.Fatal("the host file is torn")
			}
		}
	})
}

// A change event refreshes only small files whose cached bytes are stale: a file that grew past the
// small limit loses its bytes instead of crossing the link again, and an unchanged one is kept.
func TestRefreshKeepsCacheBounded(t *testing.T) {
	f := newFixture(t, nil)
	f.st.cfg.SmallFile = 8
	ctx := t.Context()
	path := filepath.Join(f.root, "a.md")
	if err := os.MkdirAll(f.root, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(path, []byte("tiny"), 0o644); err != nil {
		t.Fatal(err)
	}
	if _, _, err := f.st.Read(ctx, "a.md", 0); err != nil {
		t.Fatal(err)
	}
	f.st.refresh(ctx, []string{"a.md"})
	if !f.st.cache.has("a.md") {
		t.Fatal("an unchanged small file lost its cached bytes")
	}
	if err := os.WriteFile(path, bytes.Repeat([]byte("x"), 100), 0o644); err != nil {
		t.Fatal(err)
	}
	f.st.refresh(ctx, []string{"a.md"})
	if f.st.cache.has("a.md") {
		t.Fatal("a file past the small limit kept stale cached bytes")
	}
	if i, ok := f.st.cache.info("a.md"); !ok || i.Size != 100 {
		t.Fatalf("cached info = %+v, %v, want the new size", i, ok)
	}
}
