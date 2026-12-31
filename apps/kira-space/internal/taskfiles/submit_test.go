package taskfiles

import (
	"context"
	"fmt"
	"os"
	"path/filepath"
	"reflect"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/storage/model"
)

func TestSubmitDraftAccepted(t *testing.T) {
	e := newEnv(t)
	e.disk("handovers/draft-implement.md", "# plan\nbody\n")
	r := e.submit(RoleStep, "s1")
	if f := r.find("handovers/draft-implement.md"); f.Status != StatusAccepted {
		t.Fatalf("%+v", f)
	}
	if got, ok := e.h.get("handovers/draft-implement.md"); !ok || got != "# plan\nbody\n" {
		t.Fatalf("cache = %q %v", got, ok)
	}
	// Unchanged afterwards, and a second submit reads nothing.
	e.st.reads = 0
	if f := e.submit(RoleStep, "s1").find("handovers/draft-implement.md"); f.Status != StatusUnchanged {
		t.Fatalf("%+v", f)
	}
	if e.st.reads != 0 {
		t.Fatalf("unchanged file was read %d times", e.st.reads)
	}
	if c := e.submit(RoleStep, "s1").Counts(); c != (Counts{}) {
		t.Fatalf("counts %+v", c)
	}
}

func TestSubmitWrongStageDraftLands(t *testing.T) {
	e := newEnv(t)
	e.disk("handovers/draft-review.md", "x\n")
	f := e.submit(RoleStep, "s1").find("handovers/draft-review.md")
	if f.Status != StatusAccepted || f.Message != "handovers/draft-review.md: written for review; the task is on implement." {
		t.Fatalf("%+v", f)
	}
	if got, ok := e.h.get("handovers/draft-review.md"); !ok || got != "x\n" {
		t.Fatalf("cache = %q %v", got, ok)
	}
}

func TestSubmitRestoresKiraFiles(t *testing.T) {
	e := newEnv(t)
	e.seed("README.md", "# readme\n")
	e.seed("state.yaml", "step: a\n")
	e.disk("README.md", "hacked\n")
	if err := os.Remove(filepath.Join(e.local.Root(), "state.yaml")); err != nil {
		t.Fatal(err)
	}
	r := e.submit(RoleStep, "s1")
	for _, rel := range []string{"README.md", "state.yaml"} {
		if f := r.find(rel); f.Status != StatusRestored {
			t.Fatalf("%s: %+v", rel, f)
		}
	}
	if e.read("README.md") != "# readme\n" || e.read("state.yaml") != "step: a\n" {
		t.Fatalf("not restored: %q %q", e.read("README.md"), e.read("state.yaml"))
	}
}

func TestSubmitParseErrorHasLine(t *testing.T) {
	e := newEnv(t)
	e.disk("links.yaml", "ok\nBAD here\n")
	f := e.submit(RoleStep, "s1").find("links.yaml")
	if f.Status != StatusInvalid || f.Line != 2 || !strings.Contains(f.Message, "bad token") {
		t.Fatalf("%+v", f)
	}
	rows, _ := e.repo.Files(e.taskID)
	if len(rows) != 1 || rows[0].Review != model.TaskFileInvalid || rows[0].AcceptedSHA256 != "" {
		t.Fatalf("rows %+v", rows)
	}
	e.disk("links.yaml", "fixed\n")
	if f := e.submit(RoleStep, "s1").find("links.yaml"); f.Status != StatusAccepted {
		t.Fatalf("%+v", f)
	}
}

func TestSubmitFolderLimits(t *testing.T) {
	e := newEnv(t)
	if err := os.MkdirAll(filepath.Join(e.local.Root(), "notes"), 0o755); err != nil {
		t.Fatal(err)
	}
	if err := os.Symlink("/etc/passwd", filepath.Join(e.local.Root(), "notes/20261101T090000-ln.md")); err != nil {
		t.Fatal(err)
	}
	e.disk(".hidden/x.md", "x")
	e.disk("random.txt", "x")
	r := e.submit(RoleStep, "s1")
	if f := r.find("notes/20261101T090000-ln.md"); f.Status != StatusInvalid || !strings.Contains(f.Message, "symlink") {
		t.Fatalf("symlink: %+v", f)
	}
	if f := r.find(".hidden/x.md"); f.Status != "absent" {
		t.Fatalf("hidden reported: %+v", f)
	}
	if f := r.find("random.txt"); f.Status != StatusIgnored {
		t.Fatalf("stray: %+v", f)
	}
	// Sorts after the cap: listed nowhere, still on disk, so a truncated listing must not delete
	// it.
	const past = "notes/20261101T095900-zzz.md"
	e.seed(past, "kept\n")
	for i := 0; i < MaxFilesPerTask+1; i++ {
		e.disk(fmt.Sprintf("notes/20261101T0900%02d-%03d.md", i%60, i), "n")
	}
	r = e.submit(RoleStep, "s1")
	if f := r.find("."); f.Status != StatusInvalid || !strings.Contains(f.Message, "more than 500 files") {
		t.Fatalf("501 files: %+v", f)
	}
	if f := r.find(past); f.Status != "absent" {
		t.Fatalf("unlisted indexed file handled: %+v", f)
	}
	if _, ok := e.h.get(past); !ok {
		t.Fatal("unlisted indexed file dropped from the cache")
	}
	if f := e.submit(RoleStep, "s1", past).find(past); f.Status != StatusInvalid || !strings.Contains(f.Message, "not read") {
		t.Fatalf("named unlisted file: %+v", f)
	}
}

func TestWriteRecover(t *testing.T) {
	e := newEnv(t)
	ctx := context.Background()
	// Crash after the file write, before the database side: intent and file match.
	if err := e.svc.putIntent(e.taskID, "notes/20261101T090000-a1.md", sum([]byte("n\n")), "user"); err != nil {
		t.Fatal(err)
	}
	e.disk("notes/20261101T090000-a1.md", "n\n")
	// Crash before the file write: intent without a file.
	if err := e.svc.putIntent(e.taskID, "notes/20261101T090001-b2.md", sum([]byte("m\n")), "user"); err != nil {
		t.Fatal(err)
	}
	if err := e.svc.Recover(ctx); err != nil {
		t.Fatal(err)
	}
	if in, _ := e.repo.Intents(); len(in) != 0 {
		t.Fatalf("intents left: %+v", in)
	}
	rows, _ := e.repo.Files(e.taskID)
	if len(rows) != 1 || rows[0].RelPath != "notes/20261101T090000-a1.md" || rows[0].Review != model.TaskFileAccepted {
		t.Fatalf("rows %+v", rows)
	}
}

// A file whose hash equals an open Kira write intent is Kira mid-write: submit leaves it to that
// transaction.
func TestSubmitSkipsOpenIntent(t *testing.T) {
	e := newEnv(t)
	const rel = "notes/20261101T090000-a1.md"
	e.seed(rel, "other note\n")
	e.disk(rel, "kira rewrite\n")
	err := e.svc.cfg.Index.InTx(func(tx Tx) error {
		return tx.PutIntent(model.TaskFileIntent{TaskID: e.taskID, RelPath: rel, SHA256: sum([]byte("kira rewrite\n")), Writer: string(RoleKira), CreatedAt: 1})
	})
	if err != nil {
		t.Fatal(err)
	}
	if res := e.submit(RoleStep, "s1", rel); len(res.Files) != 0 {
		t.Fatalf("results %+v, want none for a file Kira is writing", res.Files)
	}
	e.disk(rel, "agent edit\n")
	if f := e.submit(RoleStep, "s1", rel).find(rel); f.Status != StatusAccepted {
		t.Fatalf("a file that is not what Kira writes: %+v", f)
	}
}

// Unapplied names what differs from the accepted copy and writes no row.
func TestUnapplied(t *testing.T) {
	e := newEnv(t)
	const (
		settled = "notes/20261101T090000-settled.md"
		writing = "notes/20261101T090001-writing.md"
		changed = "notes/20261101T090002-changed.md"
		gone    = "notes/20261101T090003-gone.md"
		invalid = "links.yaml"
		fresh   = "notes/20261101T090004-new.md"
	)
	for _, rel := range []string{settled, writing, changed, gone} {
		e.seed(rel, "kept\n")
	}
	e.disk(writing, "kira rewrite\n")
	err := e.svc.cfg.Index.InTx(func(tx Tx) error {
		return tx.PutIntent(model.TaskFileIntent{TaskID: e.taskID, RelPath: writing, SHA256: sum([]byte("kira rewrite\n")), Writer: string(RoleKira), CreatedAt: 1})
	})
	if err != nil {
		t.Fatal(err)
	}
	e.disk(changed, "edited outside\n")
	if err := os.Remove(filepath.Join(e.local.Root(), gone)); err != nil {
		t.Fatal(err)
	}
	e.disk(invalid, "BAD here\n")
	e.submit(RoleStep, "s1", invalid)
	e.disk(fresh, "never applied\n")
	before, err := e.repo.Files(e.taskID)
	if err != nil {
		t.Fatal(err)
	}

	got, err := e.svc.Unapplied(context.Background(), e.taskID, []string{settled, writing, changed, gone, invalid, fresh})
	if err != nil {
		t.Fatal(err)
	}
	res := Result{Files: got}
	if len(got) != 4 {
		t.Fatalf("results %+v", got)
	}
	for rel, want := range map[string]string{changed: "changed outside", gone: "removed outside", invalid: "bad token", fresh: "changed outside"} {
		if f := res.find(rel); f.Status != StatusInvalid || !strings.Contains(f.Message, want) {
			t.Fatalf("%s: %+v, want %q", rel, f, want)
		}
	}
	after, err := e.repo.Files(e.taskID)
	if err != nil {
		t.Fatal(err)
	}
	if !reflect.DeepEqual(before, after) {
		t.Fatalf("rows changed: %+v -> %+v", before, after)
	}
}
