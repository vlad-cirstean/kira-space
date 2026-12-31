package gitsession

import (
	"context"
	"os/exec"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview"
)

func buildCommentFixture(t *testing.T) (dir, sha1 string, entry *RepoEntry) {
	t.Helper()
	if _, err := exec.LookPath("git"); err != nil {
		t.Skip("git not on PATH")
	}
	dir = t.TempDir()
	runInc(t, dir, "init", "-q", "-b", "main")
	writeIncFile(t, dir, "a.txt", "line1\nline2\nline3\n")
	runInc(t, dir, "add", "a.txt")
	sha1 = commitInc(t, dir, "initial commit")
	entry, _ = newIncrementalTestEntry(t, dir)
	return dir, sha1, entry
}

func addTestComment(t *testing.T, ctx context.Context, entry *RepoEntry, at string, r gitreview.LineRange) CommentEntry {
	t.Helper()
	added, err := entry.AddComment(ctx, "main", "a.txt", at, r, "note", "")
	if err != nil {
		t.Fatalf("AddComment: %v", err)
	}
	return added
}

// Tier 0: a.txt never moves, an unrelated file changes; blob-oid equality answers "exact", no diff
// spawn.
func TestAnchorOne_ExactAfterUnrelatedCommits(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	dir, sha1, entry := buildCommentFixture(t)
	added := addTestComment(t, ctx, entry, sha1, gitreview.LineRange{Start: 2, End: 2})

	writeIncFile(t, dir, "b.txt", "unrelated\n")
	runInc(t, dir, "add", "b.txt")
	commitInc(t, dir, "unrelated commit")

	result, err := entry.ListComments(ctx, "main", "")
	if err != nil {
		t.Fatalf("ListComments: %v", err)
	}
	if len(result.Comments) != 1 {
		t.Fatalf("len(Comments) = %d, want 1", len(result.Comments))
	}
	got := result.Comments[0]
	if got.ID != added.ID {
		t.Fatalf("ID = %s, want %s", got.ID, added.ID)
	}
	if got.Anchor != gitreview.AnchorExact {
		t.Fatalf("Anchor = %q, want exact", got.Anchor)
	}
	if got.Range != (gitreview.LineRange{Start: 2, End: 2}) {
		t.Fatalf("Range = %+v, want {2 2}", got.Range)
	}
}

func TestAnchorOne_ProjectedWhenLinesShiftAbove(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	dir, sha1, entry := buildCommentFixture(t)
	addTestComment(t, ctx, entry, sha1, gitreview.LineRange{Start: 2, End: 2})

	writeIncFile(t, dir, "a.txt", "x1\nx2\nx3\nx4\nx5\nline1\nline2\nline3\n")
	runInc(t, dir, "add", "a.txt")
	commitInc(t, dir, "insert five lines above")

	result, err := entry.ListComments(ctx, "main", "")
	if err != nil {
		t.Fatalf("ListComments: %v", err)
	}
	got := result.Comments[0]
	if got.Anchor != gitreview.AnchorProjected {
		t.Fatalf("Anchor = %q, want projected", got.Anchor)
	}
	if got.Range != (gitreview.LineRange{Start: 7, End: 7}) {
		t.Fatalf("Range = %+v, want {7 7} (shifted by five)", got.Range)
	}
}

func TestAnchorOne_RemovedWhenCommentedLinesDeleted(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	dir, sha1, entry := buildCommentFixture(t)
	addTestComment(t, ctx, entry, sha1, gitreview.LineRange{Start: 2, End: 2})

	writeIncFile(t, dir, "a.txt", "line1\nline3\n")
	runInc(t, dir, "add", "a.txt")
	commitInc(t, dir, "delete line 2")

	result, err := entry.ListComments(ctx, "main", "")
	if err != nil {
		t.Fatalf("ListComments: %v", err)
	}
	got := result.Comments[0]
	if got.Anchor != gitreview.AnchorRemoved {
		t.Fatalf("Anchor = %q, want removed", got.Anchor)
	}
	if got.Range != (gitreview.LineRange{Start: 2, End: 2}) {
		t.Fatalf("Range = %+v, want the stored {2 2}", got.Range)
	}
}

func TestAnchorOne_StaleAfterAmend(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	dir, sha1, entry := buildCommentFixture(t)
	addTestComment(t, ctx, entry, sha1, gitreview.LineRange{Start: 2, End: 2})

	writeIncFile(t, dir, "a.txt", "line1\nline2\nline3-changed\n")
	runInc(t, dir, "add", "a.txt")
	runInc(t, dir, "-c", "commit.gpgsign=false", "commit", "--amend", "--no-edit")

	result, err := entry.ListComments(ctx, "main", "")
	if err != nil {
		t.Fatalf("ListComments: %v", err)
	}
	got := result.Comments[0]
	if got.Anchor != gitreview.AnchorStale {
		t.Fatalf("Anchor = %q, want stale", got.Anchor)
	}
	if got.Range != (gitreview.LineRange{Start: 2, End: 2}) {
		t.Fatalf("Range = %+v, want the stored {2 2}", got.Range)
	}
	if got.AnchorSHA != sha1 {
		t.Fatalf("AnchorSHA = %q, want the original %q", got.AnchorSHA, sha1)
	}
}

func TestAnchorOne_StaleAfterPrune(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	dir, sha1, entry := buildCommentFixture(t)
	addTestComment(t, ctx, entry, sha1, gitreview.LineRange{Start: 2, End: 2})

	writeIncFile(t, dir, "a.txt", "line1\nline2\nline3-changed\n")
	runInc(t, dir, "add", "a.txt")
	runInc(t, dir, "-c", "commit.gpgsign=false", "commit", "--amend", "--no-edit")
	runInc(t, dir, "reflog", "expire", "--expire=now", "--all")
	runInc(t, dir, "gc", "--prune=now")

	result, err := entry.ListComments(ctx, "main", "")
	if err != nil {
		t.Fatalf("ListComments: %v", err)
	}
	got := result.Comments[0]
	if got.Anchor != gitreview.AnchorStale {
		t.Fatalf("Anchor = %q, want stale", got.Anchor)
	}
}

func TestAnchorOne_ExactAtExplicitOlderRevision(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	dir, sha1, entry := buildCommentFixture(t)
	addTestComment(t, ctx, entry, sha1, gitreview.LineRange{Start: 2, End: 2})

	writeIncFile(t, dir, "a.txt", "line1\nline2-changed\nline3\n")
	runInc(t, dir, "add", "a.txt")
	commitInc(t, dir, "change line 2")
	writeIncFile(t, dir, "a.txt", "line1\nline2-changed-again\nline3\n")
	runInc(t, dir, "add", "a.txt")
	commitInc(t, dir, "change line 2 again")

	result, err := entry.ListComments(ctx, "main", sha1)
	if err != nil {
		t.Fatalf("ListComments: %v", err)
	}
	if result.At != sha1 {
		t.Fatalf("At = %q, want the requested %q, not the tip", result.At, sha1)
	}
	got := result.Comments[0]
	if got.Anchor != gitreview.AnchorExact {
		t.Fatalf("Anchor = %q, want exact", got.Anchor)
	}
	if got.Range != (gitreview.LineRange{Start: 2, End: 2}) {
		t.Fatalf("Range = %+v, want {2 2}", got.Range)
	}
}

// A reply is stored before its anchoring: a failure there must not report it as failed.
func TestReplyComment_SucceedsWhenBranchIsGone(t *testing.T) {
	t.Parallel()
	ctx := context.Background()
	_, sha1, entry := buildCommentFixture(t)
	added, err := entry.AddComment(ctx, "gone", "a.txt", sha1, gitreview.LineRange{Start: 2, End: 2}, "note", "")
	if err != nil {
		t.Fatalf("AddComment: %v", err)
	}
	got, err := entry.ReplyComment(ctx, "gone", added.ID, "reply")
	if err != nil || got.Anchor != gitreview.AnchorStale || len(got.Replies) != 1 {
		t.Fatalf("ReplyComment = %+v, %v", got, err)
	}
}
