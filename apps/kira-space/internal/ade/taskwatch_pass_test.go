package ade

import (
	"context"
	"errors"
	"os"
	"path/filepath"
	"strings"
	"sync/atomic"
	"testing"
	"time"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
	"github.com/kirathecat/kira-studio/apps/kira-space/internal/taskfiles"
	"github.com/kirathecat/kira-studio/internal/agentmcp"
	"github.com/kirathecat/kira-studio/internal/fileservice"
	"github.com/kirathecat/kira-studio/internal/harness"
)

// passBoard is a stateBoard with a session s1 on t1 and a task folder to write in.
func passBoard(t *testing.T) (*boardHarness, string) {
	t.Helper()
	h, _ := stateBoard(t)
	if err := h.repos.AdeSessions.InsertTUI(model.AdeSession{ID: "s1", Mode: model.AdeSessionModeTUI, TaskID: "t1", Cwd: "/w", State: model.AdeSessionStateRunning, StartedAt: 1, LastActiveAt: 1}); err != nil {
		t.Fatal(err)
	}
	folder := filepath.Join(h.board.deps.FilesDir, "t1")
	if err := os.MkdirAll(filepath.Join(folder, "notes"), 0o755); err != nil {
		t.Fatal(err)
	}
	return h, folder
}

func passWrite(t *testing.T, folder, rel, body string) {
	t.Helper()
	if err := os.WriteFile(filepath.Join(folder, rel), []byte(body), 0o644); err != nil {
		t.Fatal(err)
	}
}

// acceptedBy is who the index credits rel to, "" when it was never applied.
func acceptedBy(t *testing.T, b *TaskBoard, rel string) string {
	t.Helper()
	rows, err := b.files.idx.Files("t1")
	if err != nil {
		t.Fatal(err)
	}
	for _, r := range rows {
		if r.RelPath == rel && r.Review == model.TaskFileAccepted {
			return r.AcceptedBy
		}
	}
	return ""
}

func reported(b *TaskBoard, rel string) bool {
	for _, e := range b.files.fileErrorsOf("t1") {
		if e.Path == rel {
			return true
		}
	}
	return false
}

func unwatchable(fileservice.WatchOptions) (*fileservice.Watcher, error) {
	return nil, errors.New("no watcher")
}

// unknownWriter is what a pass with no event credits: the step role, no session.
const unknownWriter = string(taskfiles.RoleStep)

func TestTaskWatchUnwatched(t *testing.T) {
	h, folder := passBoard(t)
	b := h.board
	b.deps.WatchFolder = unwatchable
	passWrite(t, folder, "notes/old.md", "Before the grant.")

	call := agentmcp.SpaceCall{TaskID: "t1", SessionID: "s1", Role: agentmcp.RoleStep}
	b.watchTask(call)
	eventually(t, "the unapplied file to be reported", func() bool { return reported(b, "notes/old.md") })

	passWrite(t, folder, "notes/a.md", "Saved after the grant.")
	orch := agentmcp.SpaceCall{TaskID: "t1", Role: agentmcp.RoleOrchestrator}
	if _, err := b.FinishStep(context.Background(), orch, agentmcp.FinishStepArgs{Name: "build", Outcome: "done"}); err != nil {
		t.Fatal(err)
	}
	if got := acceptedBy(t, b, "notes/a.md"); got != unknownWriter {
		t.Fatalf("notes/a.md accepted by %q after the finish, want %q", got, unknownWriter)
	}
	if got := acceptedBy(t, b, "notes/old.md"); got != "" {
		t.Fatalf("notes/old.md accepted by %q, want unapplied", got)
	}

	passWrite(t, folder, "notes/b.md", "Saved later.")
	b.OnTurnEnd("s1")
	eventually(t, "the turn end to apply notes/b.md", func() bool { return acceptedBy(t, b, "notes/b.md") == unknownWriter })

	passWrite(t, folder, "notes/c.md", "Saved last.")
	b.unwatchTask(call)
	b.watchWG.Wait()
	if got := acceptedBy(t, b, "notes/c.md"); got != unknownWriter {
		t.Fatalf("notes/c.md accepted by %q after the last release, want %q", got, unknownWriter)
	}
}

func TestTaskWatchRescan(t *testing.T) {
	h, folder := passBoard(t)
	b := h.board
	// A live watcher that sees nothing of the task folder: every event is lost.
	other := t.TempDir()
	b.deps.WatchFolder = func(fileservice.WatchOptions) (*fileservice.Watcher, error) {
		return fileservice.Host().Watch(fileservice.WatchOptions{Names: []string{other}})
	}
	passWrite(t, folder, "notes/old.md", "Before the grant.")
	call := agentmcp.SpaceCall{TaskID: "t1", SessionID: "s1", Role: agentmcp.RoleStep}
	b.watchTask(call)
	eventually(t, "the unapplied file to be reported", func() bool { return reported(b, "notes/old.md") })

	passWrite(t, folder, "notes/missed.md", "Missed save.")
	b.watchMu.Lock()
	tw := b.watches["t1"]
	b.watchMu.Unlock()
	tw.handle(fileservice.Event{Rescan: true})
	eventually(t, "the rescan to apply the missed save", func() bool { return acceptedBy(t, b, "notes/missed.md") == "s1" })
	if got := acceptedBy(t, b, "notes/old.md"); got != "" || !reported(b, "notes/old.md") {
		t.Fatalf("notes/old.md accepted by %q, reported %v, want left alone", got, reported(b, "notes/old.md"))
	}
}

// The last release can come before the file event of a save is handled.
func TestTaskWatchLastReleaseFindsUnhandledSave(t *testing.T) {
	h, folder := passBoard(t)
	b := h.board
	// A live watcher that sees nothing of the task folder.
	other := t.TempDir()
	b.deps.WatchFolder = func(fileservice.WatchOptions) (*fileservice.Watcher, error) {
		return fileservice.Host().Watch(fileservice.WatchOptions{Names: []string{other}})
	}
	call := agentmcp.SpaceCall{TaskID: "t1", SessionID: "s1", Role: agentmcp.RoleStep}
	b.watchTask(call)
	passWrite(t, folder, "notes/late.md", "Saved as the session ended.")
	b.unwatchTask(call)
	b.watchWG.Wait()
	if got := acceptedBy(t, b, "notes/late.md"); got != "s1" {
		t.Fatalf("notes/late.md accepted by %q, want s1", got)
	}
}

type failOnceIndex struct {
	taskfiles.Index
	fail *atomic.Bool
}

func (x failOnceIndex) Files(taskID string) ([]model.TaskFile, error) {
	if x.fail.CompareAndSwap(true, false) {
		return nil, errors.New("index is busy")
	}
	return x.Index.Files(taskID)
}

func TestTaskWatchFailedPassRetries(t *testing.T) {
	h, folder := passBoard(t)
	b := h.board
	b.deps.WatchFolder = unwatchable
	call := agentmcp.SpaceCall{TaskID: "t1", SessionID: "s1", Role: agentmcp.RoleStep}
	b.watchTask(call)
	b.watchMu.Lock()
	tw := b.watches["t1"]
	b.watchMu.Unlock()

	fail := &atomic.Bool{}
	idx := b.files.idx
	b.files.idx = failOnceIndex{Index: idx, fail: fail}
	passWrite(t, folder, "notes/a.md", "Saved.")
	// A pass over the save alone: the restore of Kira's own files reads the index too.
	tw.pass.Lock()
	tw.scan(context.Background(), tw.unknown())
	tw.mu.Lock()
	clear(tw.kira)
	tw.mu.Unlock()
	fail.Store(true)
	tw.drain(context.Background())
	tw.pass.Unlock()
	if fail.Load() || acceptedBy(t, b, "notes/a.md") != "" {
		t.Fatalf("the first pass did not fail")
	}
	b.flushTaskFiles("t1", false)
	if got := acceptedBy(t, b, "notes/a.md"); got != unknownWriter {
		t.Fatalf("notes/a.md accepted by %q after the next pass, want %q", got, unknownWriter)
	}
}

// Kira's own writes raise events too: outside every window they must stay silent.
func TestTaskWatchKiraWriteIsNotReported(t *testing.T) {
	tr, _, live, clock := newTestTracker(t)
	res := composeAndSpawn(t, tr, live, PrepareArgs{TaskID: "t1", Cwd: "/repo"})
	sessions, _ := listSessions(tr)
	rec := sessions[0].ID
	tr.HandleEvent(harness.AgentEvent{TerminalID: res.TerminalID, Event: harness.EventToolStart, ToolName: "Write", ToolUseID: "u1"})
	tr.HandleEvent(harness.AgentEvent{TerminalID: res.TerminalID, Event: harness.EventToolEnd, ToolUseID: "u1"})
	clock.advance(toolWindowGrace + 1)

	h, folder := passBoard(t)
	b := h.board
	b.deps.Tracker = tr
	b.watchTask(agentmcp.SpaceCall{TaskID: "t1", SessionID: rec, Role: agentmcp.RoleStep})
	if _, err := b.AddNote(context.Background(), "t1", "Added in the app."); err != nil {
		t.Fatal(err)
	}
	passWrite(t, folder, "notes/user.md", "Typed in an editor.")
	eventually(t, "the outside save to be reported", func() bool { return reported(b, "notes/user.md") })
	if errs := b.files.fileErrorsOf("t1"); len(errs) != 1 {
		t.Fatalf("fileErrors = %+v, want only the outside save", errs)
	}
}

// Kira's own files come back after any change, with the same rev; nothing is reported.
func TestTaskWatchRestoresKiraFiles(t *testing.T) {
	h, folder := passBoard(t)
	b := h.board
	b.deps.WatchFolder = unwatchable
	call := agentmcp.SpaceCall{TaskID: "t1", SessionID: "s1", Role: agentmcp.RoleStep}
	b.watchTask(call)
	b.writeStateNow("t1", false)
	b.flushTaskFiles("t1", false)

	read := func(rel string) string {
		t.Helper()
		raw, err := os.ReadFile(filepath.Join(folder, rel))
		if err != nil {
			t.Fatal(err)
		}
		return string(raw)
	}
	outside := filepath.Join(t.TempDir(), "outside")
	for _, rel := range []string{taskfiles.ReadmeFile, taskfiles.StateFile} {
		path := filepath.Join(folder, rel)
		want := read(rel)
		for name, tamper := range map[string]func(){
			"edit":   func() { passWrite(t, folder, rel, "rev: 999\n") },
			"delete": func() {},
			"link":   func() { passWrite(t, filepath.Dir(outside), "outside", "theirs"); _ = os.Symlink(outside, path) },
			"folder": func() { _ = os.Mkdir(path, 0o755) },
		} {
			if name != "edit" {
				if err := os.Remove(path); err != nil {
					t.Fatal(err)
				}
			}
			tamper()
			b.flushTaskFiles("t1", false)
			if got := read(rel); got != want {
				t.Fatalf("%s after %s = %q, want Kira's bytes back", rel, name, got)
			}
		}
	}
	if raw, err := os.ReadFile(outside); err != nil || string(raw) != "theirs" {
		t.Fatalf("link target = %q %v, want it untouched", raw, err)
	}
	if errs := b.files.fileErrorsOf("t1"); len(errs) != 0 {
		t.Fatalf("fileErrors = %+v, want none", errs)
	}

	version := func() time.Time {
		t.Helper()
		info, err := os.Stat(filepath.Join(folder, taskfiles.ReadmeFile))
		if err != nil {
			t.Fatal(err)
		}
		return info.ModTime()
	}
	before := version()
	b.flushTaskFiles("t1", false)
	if !version().Equal(before) {
		t.Fatal("a settled file was written again")
	}
}

// With no render since the app started, an edited state.yaml is rendered again, never deleted.
func TestRestoreStateWithoutRender(t *testing.T) {
	h, folder := passBoard(t)
	b := h.board
	passWrite(t, folder, taskfiles.StateFile, "rev: 7\nbogus: true\n")
	if _, err := b.restoreKiraFiles(context.Background(), "t1", []string{taskfiles.StateFile}); err != nil {
		t.Fatal(err)
	}
	raw, err := os.ReadFile(filepath.Join(folder, taskfiles.StateFile))
	if err != nil || !strings.Contains(string(raw), "rev: 8\n") || strings.Contains(string(raw), "bogus") {
		t.Fatalf("state.yaml = %q %v, want a fresh render", raw, err)
	}
}
