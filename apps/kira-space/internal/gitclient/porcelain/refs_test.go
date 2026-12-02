package porcelain_test

import (
	"os/exec"
	"strings"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitclient/porcelain"
)

func byRefname(rows []porcelain.RefRow, refname string) *porcelain.RefRow {
	for i := range rows {
		if rows[i].Refname == refname {
			return &rows[i]
		}
	}
	return nil
}

// TestParseRefRows_Heads proves the NUL-framed eleven-field record: all three %(upstream:track)
// shapes, the trailing-empty-field case (a branch's own %(taggerdate:unix) is empty and last),
// isHead, and checkedOutIn for a branch checked out in a linked worktree.
func TestParseRefRows_Heads(t *testing.T) {
	t.Parallel()
	rows, err := porcelain.ParseRefRows(readDiffFixture(t, "refs/heads.bin"), false)
	if err != nil {
		t.Fatalf("ParseRefRows: %v", err)
	}
	if len(rows) != 4 {
		t.Fatalf("got %d rows, want 4: %+v", len(rows), rows)
	}

	main := byRefname(rows, "refs/heads/main")
	if main == nil {
		t.Fatal("no refs/heads/main row")
	}
	if main.Kind != "branch" || main.ShortName != "main" {
		t.Fatalf("main = %+v", main)
	}
	if !main.IsHead {
		t.Fatal("main should be HEAD")
	}
	// %(worktreepath) is populated for the branch checked out in ANY worktree, including this
	// session's own (probe P2) — the "elsewhere" subtraction is gitsession's own job
	// (subtractOwnWorktree,), not this parser's, so the raw path is expected here.
	if main.CheckedOutIn == nil || *main.CheckedOutIn == "" {
		t.Fatal("main.CheckedOutIn should be populated (checked out in the main worktree)")
	}
	track, ok := main.Track.(porcelain.RefTrack)
	if !ok || track.Ahead != 1 || track.Behind != 0 {
		t.Fatalf("main.Track = %#v, want RefTrack{Ahead:1}", main.Track)
	}
	if main.Upstream == nil || *main.Upstream != "refs/remotes/origin/main" {
		t.Fatalf("main.Upstream = %v", main.Upstream)
	}

	gone := byRefname(rows, "refs/heads/gonebranch")
	if gone == nil {
		t.Fatal("no gonebranch row")
	}
	if s, ok := gone.Track.(string); !ok || s != "gone" {
		t.Fatalf("gonebranch.Track = %#v, want \"gone\"", gone.Track)
	}

	feature2 := byRefname(rows, "refs/heads/feature2")
	if feature2 == nil {
		t.Fatal("no feature2 row")
	}
	if feature2.Track != nil {
		t.Fatalf("feature2.Track = %#v, want nil (no upstream at all — the empty shape)", feature2.Track)
	}
	if feature2.CheckedOutIn == nil || *feature2.CheckedOutIn == "" {
		t.Fatal("feature2.CheckedOutIn should name the linked worktree's path")
	}
	if !strings.HasSuffix(*feature2.CheckedOutIn, "wt") {
		t.Fatalf("feature2.CheckedOutIn = %q, want it to end in the worktree dir", *feature2.CheckedOutIn)
	}
	// Every branch/remote-branch row's own trailing field (taggerdate:unix) is empty and last —
	// parseRefRow must still see all 11 NUL-delimited fields rather than silently dropping it.
	if feature2.Annotation != nil {
		t.Fatalf("feature2.Annotation = %+v, want nil (not a tag at all)", feature2.Annotation)
	}

	remote := byRefname(rows, "refs/remotes/origin/main")
	if remote == nil {
		t.Fatal("no refs/remotes/origin/main row")
	}
	if remote.Kind != "remoteBranch" || remote.ShortName != "origin/main" {
		t.Fatalf("remote = %+v", remote)
	}
}

// TestParseRefRows_Tags proves the NUL-framed thirteen-field record (/probe P1/P3): a lightweight
// tag's borrowed commit subject must be discarded, and an annotated tag's multi-line body must
// round-trip through the %00+\n framing intact.
func TestParseRefRows_Tags(t *testing.T) {
	t.Parallel()
	rows, err := porcelain.ParseRefRows(readDiffFixture(t, "refs/tags.bin"), true)
	if err != nil {
		t.Fatalf("ParseRefRows: %v", err)
	}
	if len(rows) != 2 {
		t.Fatalf("got %d rows, want 2: %+v", len(rows), rows)
	}

	light := byRefname(rows, "refs/tags/v-light")
	if light == nil {
		t.Fatal("no v-light row")
	}
	if light.Kind != "tag" || light.ShortName != "v-light" {
		t.Fatalf("v-light = %+v", light)
	}
	if light.Annotation != nil {
		t.Fatalf("v-light.Annotation = %+v, want nil — its %%(contents:subject) is the pointed-at "+
			"commit's own subject and must never be stored as this tag's annotation", light.Annotation)
	}
	if light.PeeledObjectID != nil {
		t.Fatalf("v-light.PeeledObjectID = %v, want nil (not annotated, nothing to peel)", light.PeeledObjectID)
	}

	ann := byRefname(rows, "refs/tags/v-ann")
	if ann == nil {
		t.Fatal("no v-ann row")
	}
	if ann.Annotation == nil {
		t.Fatal("v-ann.Annotation is nil, want the annotation")
	}
	if ann.Annotation.Tagger != "Kira Fixture" {
		t.Fatalf("tagger = %q", ann.Annotation.Tagger)
	}
	if ann.Annotation.Subject != "Annotated subject" {
		t.Fatalf("subject = %q", ann.Annotation.Subject)
	}
	if ann.Annotation.Body != "Body line one.\nBody line two.\n" {
		t.Fatalf("body = %q, want the raw-newline body to round-trip through NUL framing", ann.Annotation.Body)
	}
	if ann.PeeledObjectID == nil || *ann.PeeledObjectID == "" {
		t.Fatal("v-ann.PeeledObjectID should name the pointed-at commit")
	}
	if ann.ObjectID == *ann.PeeledObjectID {
		t.Fatal("v-ann.ObjectID (the TAG OBJECT's own sha) must differ from PeeledObjectID (the commit it points at)")
	}
}

func TestParseRefRows_EmptyInput(t *testing.T) {
	t.Parallel()
	rows, err := porcelain.ParseRefRows(nil, false)
	if err != nil || len(rows) != 0 {
		t.Fatalf("ParseRefRows(nil, false) = %v, %v", rows, err)
	}
	rows, err = porcelain.ParseRefRows(nil, true)
	if err != nil || len(rows) != 0 {
		t.Fatalf("ParseRefRows(nil, true) = %v, %v", rows, err)
	}
}

// TestParseRefRows_NULFramingMalformed proves the %00+\n framing invariant is actually checked —
// a stream whose final split does not leave exactly "\n" is a malformed stream, not a silent skip.
func TestParseRefRows_NULFramingMalformed(t *testing.T) {
	t.Parallel()
	raw := []byte("refs/tags/x\x00sha\x00commit\x00\x00\x000\x00 \x00\x00\x00\x00\x00subj\x00body\x00")
	if _, err := porcelain.ParseRefRows(raw, true); err == nil {
		t.Fatal("expected an error for a stream missing its trailing \\n after the final NUL")
	}
}

// TestParseRefRows_WorktreePathComposesToNFC is the tier-1 positive: %(worktreepath) is an absolute
// worktree directory, so a decomposed spelling in git's own output must come back composed.
func TestParseRefRows_WorktreePathComposesToNFC(t *testing.T) {
	t.Parallel()
	decomposedE := string([]byte{0x65, 0xcc, 0x81}) // "e" + U+0301, decomposed "é"
	composedE := string([]byte{0xc3, 0xa9})         // U+00E9, composed "é"

	record := "refs/heads/main\x00" + strings.Repeat("a", 40) + "\x00commit\x00\x00\x000\x00*\x00\x00" +
		"/repo/caf" + decomposedE + "\x00\x00\x00\n"

	rows, err := porcelain.ParseRefRows([]byte(record), false)
	if err != nil {
		t.Fatalf("ParseRefRows: %v", err)
	}
	if len(rows) != 1 {
		t.Fatalf("got %d rows, want 1: %+v", len(rows), rows)
	}
	want := "/repo/caf" + composedE
	if rows[0].CheckedOutIn == nil || *rows[0].CheckedOutIn != want {
		t.Fatalf("CheckedOutIn = %v, want %q (composed)", rows[0].CheckedOutIn, want)
	}
}

// setupRepoWithRemoteHead builds a repo with a real bare remote and runs `git remote set-head`
// against it — the exact condition every `git clone`d repo is already in, and the one that
// produces the symbolic refs/remotes/<remote>/HEAD pointer TestHeadsRefsArgs_
// ExcludesRemoteHeadPointer and TestLogSessionArgs_ExcludesRemoteHeadDecoration are about.
func setupRepoWithRemoteHead(t *testing.T) *repoBuilder {
	t.Helper()
	b := newRepoBuilder(t)
	b.commit("f.txt", "hello\n", "c1")
	remoteDir := t.TempDir()
	init := exec.Command("git", "init", "-q", "--bare", "-b", "main")
	init.Dir = remoteDir
	if out, err := init.CombinedOutput(); err != nil {
		t.Fatalf("git init --bare: %v\n%s", err, out)
	}
	b.git("remote", "add", "origin", remoteDir)
	b.git("push", "-q", "-u", "origin", "main")
	b.git("remote", "set-head", "origin", "main")
	return b
}

func TestHeadsRefsArgs_ExcludesRemoteHeadPointer(t *testing.T) {
	t.Parallel()
	b := setupRepoWithRemoteHead(t)
	out := captureRaw(t, b.dir, porcelain.HeadsRefsArgs())
	if strings.Contains(string(out), "refs/remotes/origin/HEAD") {
		t.Fatalf("HeadsRefsArgs output still contains the symbolic origin/HEAD pointer:\n%s", out)
	}
	if !strings.Contains(string(out), "refs/remotes/origin/main") {
		t.Fatalf("HeadsRefsArgs output missing the real refs/remotes/origin/main:\n%s", out)
	}
}

func TestLogSessionArgs_ExcludesRemoteHeadDecoration(t *testing.T) {
	t.Parallel()
	b := setupRepoWithRemoteHead(t)
	out := captureRaw(t, b.dir, porcelain.LogSessionArgs(porcelain.WalkSpec{}))
	if strings.Contains(string(out), "refs/remotes/origin/HEAD") {
		t.Fatalf("LogSessionArgs output still decorates a commit with the symbolic origin/HEAD pointer:\n%s", out)
	}
	if !strings.Contains(string(out), "refs/remotes/origin/main") {
		t.Fatalf("LogSessionArgs output missing the real refs/remotes/origin/main decoration:\n%s", out)
	}
}

// A worktree path may contain a raw newline: records are framed by field count, not by line.
func TestParseRefRows_WorktreePathWithNewline(t *testing.T) {
	t.Parallel()
	record := "refs/heads/wt\x00" + strings.Repeat("a", 40) + "\x00commit\x00\x00\x000\x00\x00\x00/tmp/w\nx\x00\x00\x00\n" +
		"refs/heads/main\x00" + strings.Repeat("b", 40) + "\x00commit\x00\x00\x000\x00*\x00\x00\x00\x00\x00\n"
	rows, err := porcelain.ParseRefRows([]byte(record), false)
	if err != nil {
		t.Fatalf("ParseRefRows: %v", err)
	}
	if len(rows) != 2 || rows[0].CheckedOutIn == nil || *rows[0].CheckedOutIn != "/tmp/w\nx" || rows[1].Refname != "refs/heads/main" {
		t.Fatalf("rows = %+v", rows)
	}
}
