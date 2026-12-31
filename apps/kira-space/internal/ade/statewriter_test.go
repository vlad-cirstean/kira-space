package ade

import (
	"bytes"
	"context"
	"errors"
	"os"
	"path/filepath"
	"strings"
	"sync"
	"sync/atomic"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles/store"
	"github.com/kirathecat/kira-studio/internal/testx"
)

// stateBoard is a board harness with the task file layer on and one task without branches.
func stateBoard(t *testing.T) (*boardHarness, string) {
	t.Helper()
	h := newBoardHarness(t)
	h.board.deps.FilesDir = filepath.Join(t.TempDir(), "tasks")
	h.board.deps.TaskFiles = h.repos.TaskFiles
	h.board.deps.Sessions = h.repos.AdeSessions
	h.board.initDetails()
	h.addTask("t1", model.AdeTaskKindTask)
	return h, filepath.Join(h.board.deps.FilesDir, "t1", "state.yaml")
}

func hasWriter(b *TaskBoard, id string) bool { return b.stateWriterOf(id) != nil }

func eventually(t *testing.T, what string, ok func() bool) {
	t.Helper()
	deadline := time.Now().Add(5 * time.Second)
	for !ok() {
		if time.Now().After(deadline) {
			t.Fatalf("timed out waiting for %s", what)
		}
		time.Sleep(10 * time.Millisecond)
	}
}

// An idle writer stays while a session runs and leaves once the agent stops.
func TestStateWriterIdleKeepsLiveAgent(t *testing.T) {
	old := stateIdle
	stateIdle = 60 * time.Millisecond
	t.Cleanup(func() { stateIdle = old })
	h, _ := stateBoard(t)
	b := h.board
	if err := h.repos.AdeSessions.InsertTUI(model.AdeSession{ID: "s1", Mode: model.AdeSessionModeTUI, TaskID: "t1", Cwd: "/w", State: model.AdeSessionStateRunning, StartedAt: 1, LastActiveAt: 1}); err != nil {
		t.Fatal(err)
	}
	b.markStateDirty("t1", true)
	if !hasWriter(b, "t1") {
		t.Fatal("no writer after a touch")
	}
	time.Sleep(10 * stateIdle)
	if !hasWriter(b, "t1") {
		t.Fatal("writer left while a session runs")
	}
	if err := h.repos.AdeSessions.MarkStopped("s1", 2); err != nil {
		t.Fatal(err)
	}
	eventually(t, "the writer to leave after the session stopped", func() bool { return !hasWriter(b, "t1") })
}

// An archive waits for a render in flight, so the final file is the archived one.
func TestArchiveWaitsForInFlightRender(t *testing.T) {
	h, statePath := stateBoard(t)
	b := h.board
	b.markStateDirty("t1", true)
	w := b.stateWriterOf("t1")
	// The test holds the writer lock as a render in flight would.
	w.mu.Lock()
	if err := h.repos.AdeTasks.ArchiveTask("t1", 5); err != nil {
		t.Fatal(err)
	}
	done := make(chan struct{})
	go func() {
		defer close(done)
		b.writeArchivedState("t1")
	}()
	select {
	case <-done:
		t.Fatal("archive finished while a render was in flight")
	case <-time.After(150 * time.Millisecond):
	}
	w.mu.Unlock()
	<-done
	got, err := os.ReadFile(statePath)
	if err != nil {
		t.Fatal(err)
	}
	if !strings.Contains(string(got), "archived: true") {
		t.Fatalf("state.yaml after archive:\n%s", got)
	}
	b.markStateDirty("t1", true)
	time.Sleep(3 * stateCoalesce)
	if again, _ := os.ReadFile(statePath); !bytes.Equal(again, got) {
		t.Fatalf("a later render rewrote the archived file:\n%s", again)
	}
}

// stoppedHost is a HostPlace whose task folder opens only once the host is started.
type stoppedHost struct {
	HostPlace
	dir     string
	started bool
	opens   atomic.Int64 // TaskStore calls, so a test can wait for the writer's attempt
}

type localFollower struct{ store.Store }

func (localFollower) Follow(context.Context, int, func(store.Change)) error { return nil }

func (h *stoppedHost) TaskStore(ctx context.Context, _, _ string) (store.Follower, error) {
	h.opens.Add(1)
	if !h.started && !StartsHost(ctx) {
		return nil, errors.New("host not started")
	}
	l, err := store.NewLocal(h.dir)
	return localFollower{l}, err
}

// A writer that met a stopped host keeps the on-disk rev once the host starts.
func TestStateWriterKeepsRevAcrossStoppedHost(t *testing.T) {
	h := newBoardHarness(t)
	dir := filepath.Join(t.TempDir(), "t1")
	if err := os.MkdirAll(dir, 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.WriteFile(filepath.Join(dir, "state.yaml"), []byte("rev: 12\n"), 0o644); err != nil {
		t.Fatal(err)
	}
	host := &stoppedHost{dir: dir}
	h.board.deps.Hosts = host
	h.board.deps.FilesDir = filepath.Join(t.TempDir(), "tasks")
	h.board.deps.TaskFiles = h.repos.TaskFiles
	h.board.deps.Sessions = h.repos.AdeSessions
	h.board.initDetails()
	if _, err := h.repos.AdeTasks.DB.Exec(`INSERT INTO hosts (id, name, kind, image, created_at, updated_at) VALUES ('h1', 'h1', 'docker', '{}', 0, 0)`); err != nil {
		t.Fatal(err)
	}
	if _, err := h.repos.AdeTasks.CreateTask(model.AdeTask{ID: "t1", Kind: model.AdeTaskKindTask, Title: "t1", HostID: "h1", CreatedAt: 1}, nil, nil, nil); err != nil {
		t.Fatal(err)
	}
	b := h.board
	b.markStateDirty("t1", true)
	w := b.stateWriterOf("t1")
	testx.WaitUntil(t, 10*time.Second, func() bool { return host.opens.Load() > 0 }) // the writer met the stopped host
	w.mu.Lock()
	loaded := w.loaded
	w.mu.Unlock()
	if loaded {
		t.Fatal("rev marked loaded while the host was stopped")
	}
	host.started = true
	b.writeState("t1", w, false)
	if w.rev != 13 {
		t.Fatalf("rev %d, want 13", w.rev)
	}
}

// An archive finishes while the writer waits for a board build.
func TestArchiveDuringHangingBoardBuild(t *testing.T) {
	h, statePath := stateBoard(t)
	b := h.board
	_, dir := initQueueRepo(t)
	h.addRepo("r", dir)
	runGitQueue(t, dir, "branch", "feat-a", "main")
	h.addTask("t2", model.AdeTaskKindTask, branchSpec{id: "b1", repo: "r", name: "feat-a", kind: "mine"})
	statePath = filepath.Join(filepath.Dir(filepath.Dir(statePath)), "t2", "state.yaml")

	entered, release := make(chan struct{}), make(chan struct{})
	var once sync.Once
	t.Cleanup(func() { close(release) })
	b.facts.deadline = time.Hour
	b.facts.hook = func(string) {
		once.Do(func() { close(entered) })
		<-release
	}
	b.markStateDirty("t2", true)
	select {
	case <-entered:
	case <-time.After(5 * time.Second):
		t.Fatal("the writer never built the board")
	}
	if err := h.repos.AdeTasks.ArchiveTask("t2", 5); err != nil {
		t.Fatal(err)
	}
	done := make(chan struct{})
	go func() {
		defer close(done)
		b.writeArchivedState("t2")
	}()
	select {
	case <-done:
	case <-time.After(5 * time.Second):
		t.Fatal("archive waits for the board build")
	}
	raw, err := os.ReadFile(statePath)
	if err != nil || !bytes.Contains(raw, []byte("archived: true")) {
		t.Fatalf("state.yaml after archive: %v\n%s", err, raw)
	}
}
