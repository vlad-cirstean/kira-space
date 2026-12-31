package gitreview

import (
	"bytes"
	"context"
	"errors"
	"path/filepath"
	"reflect"
	"sync"
	"testing"
	"time"
)

func newTestStore(t *testing.T) *Store {
	t.Helper()
	s := NewStore(filepath.Join(t.TempDir(), "review.db"))
	t.Cleanup(func() {
		if err := s.Close(); err != nil {
			t.Errorf("Close: %v", err)
		}
	})
	return s
}

// TestStoreBranches guards the read-only branch listing; it adds no delete path.
func TestStoreBranches(t *testing.T) {
	ctx := context.Background()
	s := newTestStore(t)

	rec := FileRecord{
		Path: "a.txt", State: "full", ReviewedAtSHA: "sha1",
		ReviewedAt: time.UnixMilli(1000), BlobOID: "oid1",
		ContentKind: ContentBinary, ContentBytes: 0, LineCount: 0,
	}
	if err := s.Put(ctx, "repo-a", "feature-1", rec, nil); err != nil {
		t.Fatalf("Put: %v", err)
	}
	if err := s.Put(ctx, "repo-a", "feature-2", rec, nil); err != nil {
		t.Fatalf("Put: %v", err)
	}
	if err := s.Put(ctx, "repo-b", "other-repo-branch", rec, nil); err != nil {
		t.Fatalf("Put: %v", err)
	}

	branches, err := s.Branches(ctx, "repo-a")
	if err != nil {
		t.Fatalf("Branches: %v", err)
	}
	got := map[string]bool{}
	for _, b := range branches {
		got[b] = true
	}
	if len(got) != 2 || !got["feature-1"] || !got["feature-2"] {
		t.Fatalf("Branches(repo-a) = %v, want exactly [feature-1 feature-2]", branches)
	}

	none, err := s.Branches(ctx, "repo-nonexistent")
	if err != nil {
		t.Fatalf("Branches: %v", err)
	}
	if len(none) != 0 {
		t.Fatalf("Branches(repo-nonexistent) = %v, want empty", none)
	}
}

// TestStorePutRecordRoundTrip guards mark, read back, re-mark: replacement, not accumulation.
func TestStorePutRecordRoundTrip(t *testing.T) {
	ctx := context.Background()
	s := newTestStore(t)

	content := []byte("line one\nline two\nline three\n")
	rec := FileRecord{
		Path: "a.txt", State: "full", ReviewedAtSHA: "sha1",
		ReviewedAt: time.UnixMilli(1000), BlobOID: "oid1",
		ContentKind: ContentText, ContentBytes: len(content), LineCount: 3,
	}
	if err := s.Put(ctx, "repo", "feature", rec, content); err != nil {
		t.Fatalf("Put: %v", err)
	}

	got, gotContent, found, err := s.Record(ctx, "repo", "feature", "a.txt")
	if err != nil || !found {
		t.Fatalf("Record: found=%v err=%v", found, err)
	}
	if got.BlobOID != "oid1" || got.State != "full" || got.LineCount != 3 {
		t.Fatalf("Record mismatch: %+v", got)
	}
	if !bytes.Equal(gotContent, content) {
		t.Fatalf("Record content = %q, want %q", gotContent, content)
	}

	// Records (the list path) skips the content column.
	all, err := s.Records(ctx, "repo", "feature")
	if err != nil {
		t.Fatalf("Records: %v", err)
	}
	if len(all) != 1 || all["a.txt"].BlobOID != "oid1" {
		t.Fatalf("Records = %+v", all)
	}

	// A second Put for the same path replaces the row.
	content2 := []byte("line one\nline two\nline three\nline four\n")
	rec2 := FileRecord{
		Path: "a.txt", State: "full", ReviewedAtSHA: "sha2",
		ReviewedAt: time.UnixMilli(2000), BlobOID: "oid2",
		ContentKind: ContentText, ContentBytes: len(content2), LineCount: 4,
	}
	if err := s.Put(ctx, "repo", "feature", rec2, content2); err != nil {
		t.Fatalf("second Put: %v", err)
	}
	all, err = s.Records(ctx, "repo", "feature")
	if err != nil {
		t.Fatalf("Records after re-mark: %v", err)
	}
	if len(all) != 1 {
		t.Fatalf("Records after re-mark has %d entries, want 1 (replacement, not accumulation): %+v", len(all), all)
	}
	if all["a.txt"].BlobOID != "oid2" || all["a.txt"].LineCount != 4 {
		t.Fatalf("Records after re-mark = %+v, want the second Put's values", all["a.txt"])
	}
}

func TestStoreUnmarkingPartOfAFullFileDemotesIt(t *testing.T) {
	ctx := context.Background()
	s := newTestStore(t)

	content := []byte("ten lines of content, one per number\n")
	full := FileRecord{
		Path: "b.txt", State: "full", ReviewedAtSHA: "sha1",
		ReviewedAt: time.UnixMilli(1000), BlobOID: "oid1",
		ContentKind: ContentText, ContentBytes: len(content), LineCount: 10,
	}
	if err := s.Put(ctx, "repo", "feature", full, content); err != nil {
		t.Fatalf("Put full: %v", err)
	}

	remaining := Subtract(Expand(10), []LineRange{{Start: 5, End: 7}})
	partial := full
	partial.State = "partial"
	partial.Ranges = remaining
	if err := s.Put(ctx, "repo", "feature", partial, content); err != nil {
		t.Fatalf("Put partial: %v", err)
	}

	got, _, found, err := s.Record(ctx, "repo", "feature", "b.txt")
	if err != nil || !found {
		t.Fatalf("Record: found=%v err=%v", found, err)
	}
	if got.State != "partial" {
		t.Fatalf("State = %q, want partial", got.State)
	}
	want := []LineRange{{1, 4}, {8, 10}}
	if !reflect.DeepEqual(got.Ranges, want) {
		t.Fatalf("Ranges = %v, want %v", got.Ranges, want)
	}
}

func TestStoreDeleteLeavesSessionRowAlone(t *testing.T) {
	ctx := context.Background()
	s := newTestStore(t)

	rec := FileRecord{Path: "a.txt", State: "full", ReviewedAtSHA: "sha1", ReviewedAt: time.UnixMilli(1000), BlobOID: "oid1"}
	if err := s.Put(ctx, "repo", "feature", rec, nil); err != nil {
		t.Fatalf("Put: %v", err)
	}
	if err := s.Delete(ctx, "repo", "feature", "a.txt"); err != nil {
		t.Fatalf("Delete: %v", err)
	}
	all, err := s.Records(ctx, "repo", "feature")
	if err != nil {
		t.Fatalf("Records: %v", err)
	}
	if len(all) != 0 {
		t.Fatalf("Records after Delete = %+v, want empty", all)
	}
	// The session row is untouched: Touch still succeeds as an update.
	if err := s.Touch(ctx, "repo", "feature"); err != nil {
		t.Fatalf("Touch after Delete: %v", err)
	}
}

// TestStorePurgeCascades guards Purge cascading file and range rows (the FK cascade).
func TestStorePurgeCascades(t *testing.T) {
	ctx := context.Background()
	s := newTestStore(t)

	content := []byte("hello\nworld\n")
	rec := FileRecord{
		Path: "a.txt", State: "partial", ReviewedAtSHA: "sha1", ReviewedAt: time.UnixMilli(1000),
		BlobOID: "oid1", ContentKind: ContentText, ContentBytes: len(content), LineCount: 2,
		Ranges: []LineRange{{1, 1}},
	}
	if err := s.Put(ctx, "repo", "feature", rec, content); err != nil {
		t.Fatalf("Put: %v", err)
	}

	if err := s.Purge(ctx, "repo", "feature"); err != nil {
		t.Fatalf("Purge: %v", err)
	}

	all, err := s.Records(ctx, "repo", "feature")
	if err != nil {
		t.Fatalf("Records after Purge: %v", err)
	}
	if len(all) != 0 {
		t.Fatalf("Records after Purge = %+v, want empty", all)
	}

	db, err := s.conn()
	if err != nil {
		t.Fatalf("conn: %v", err)
	}
	var rangeCount int
	if err := db.QueryRow(`SELECT COUNT(*) FROM review_range`).Scan(&rangeCount); err != nil {
		t.Fatalf("count review_range: %v", err)
	}
	if rangeCount != 0 {
		t.Fatalf("review_range has %d rows after Purge, want 0 (the FK cascade did not fire)", rangeCount)
	}

	// A purged session is gone, not emptied: a fresh Put recreates it.
	if err := s.Put(ctx, "repo", "feature", rec, content); err != nil {
		t.Fatalf("Put after Purge: %v", err)
	}
	all, err = s.Records(ctx, "repo", "feature")
	if err != nil {
		t.Fatalf("Records after re-Put: %v", err)
	}
	if len(all) != 1 {
		t.Fatalf("Records after re-Put = %+v, want 1 entry", all)
	}
}

// TestStoreSweepDeletesOnlyExpiredSessions guards the sweep deleting only sessions past IdleTTL.
func TestStoreSweepDeletesOnlyExpiredSessions(t *testing.T) {
	ctx := context.Background()
	s := newTestStore(t)

	rec := FileRecord{Path: "a.txt", State: "full", ReviewedAtSHA: "sha1", ReviewedAt: time.UnixMilli(1000), BlobOID: "oid1"}
	if err := s.Put(ctx, "repo", "old-branch", rec, nil); err != nil {
		t.Fatalf("Put old: %v", err)
	}
	if err := s.Put(ctx, "repo", "fresh-branch", rec, nil); err != nil {
		t.Fatalf("Put fresh: %v", err)
	}

	// Back-date last_used_at directly: Touch always uses time.Now().
	db, err := s.conn()
	if err != nil {
		t.Fatalf("conn: %v", err)
	}
	longAgo := time.Now().Add(-IdleTTL - time.Hour).UnixMilli()
	if _, err := db.Exec(`UPDATE review_session SET last_used_at = ? WHERE branch = ?`, longAgo, "old-branch"); err != nil {
		t.Fatalf("back-date old-branch: %v", err)
	}

	removed, err := s.sweep(time.Now())
	if err != nil {
		t.Fatalf("sweep: %v", err)
	}
	if removed != 1 {
		t.Fatalf("sweep removed %d sessions, want 1", removed)
	}

	oldRecords, err := s.Records(ctx, "repo", "old-branch")
	if err != nil {
		t.Fatalf("Records old-branch: %v", err)
	}
	if len(oldRecords) != 0 {
		t.Fatalf("old-branch survived the sweep: %+v", oldRecords)
	}
	freshRecords, err := s.Records(ctx, "repo", "fresh-branch")
	if err != nil {
		t.Fatalf("Records fresh-branch: %v", err)
	}
	if len(freshRecords) != 1 {
		t.Fatalf("fresh-branch did not survive the sweep: %+v", freshRecords)
	}
}

func TestStoreTouchNeverCreatesASession(t *testing.T) {
	ctx := context.Background()
	s := newTestStore(t)

	if err := s.Touch(ctx, "repo", "never-marked"); err != nil {
		t.Fatalf("Touch: %v", err)
	}
	all, err := s.Records(ctx, "repo", "never-marked")
	if err != nil {
		t.Fatalf("Records: %v", err)
	}
	if len(all) != 0 {
		t.Fatalf("Touch on a never-marked branch created records: %+v", all)
	}
}

// TestKeyedMutexSerializesSameKeyOnly guards same-key calls serializing, different keys never
// contending.
func TestKeyedMutexSerializesSameKeyOnly(t *testing.T) {
	k := newKeyedMutex()

	unlockA := k.lock("same")
	unlockedSecond := make(chan struct{})
	go func() {
		unlockB := k.lock("same") // must block until unlockA runs
		close(unlockedSecond)
		unlockB()
	}()

	select {
	case <-unlockedSecond:
		t.Fatal("a second lock on the same key acquired before the first released it")
	case <-time.After(20 * time.Millisecond):
	}
	unlockA()

	select {
	case <-unlockedSecond:
	case <-time.After(2 * time.Second):
		t.Fatal("second lock on the same key never acquired after the first released it")
	}

	// A different key never blocks on "same"'s holder.
	unlockA2 := k.lock("same")
	defer unlockA2()
	done := make(chan struct{})
	go func() {
		unlockOther := k.lock("different")
		close(done)
		unlockOther()
	}()
	select {
	case <-done:
	case <-time.After(2 * time.Second):
		t.Fatal("a lock on a different key blocked behind an unrelated key's holder")
	}
}

func TestPinnedSessionSurvivesSweepAndPurge(t *testing.T) {
	s := newTestStore(t)
	ctx := context.Background()
	rec := FileRecord{Path: "a.go", State: "full", ReviewedAtSHA: "abc", ReviewedAt: time.Now(), ContentKind: ContentBinary}
	for _, b := range []string{"pinned", "plain"} {
		if err := s.Put(ctx, "r", b, rec, nil); err != nil {
			t.Fatal(err)
		}
	}
	if err := s.SetPinned(ctx, "r", "pinned", true); err != nil {
		t.Fatal(err)
	}
	if n, err := s.sweep(time.Now().Add(IdleTTL + time.Hour)); err != nil || n != 1 {
		t.Fatalf("sweep removed %d, err %v; want 1 (plain only)", n, err)
	}
	if err := s.Purge(ctx, "r", "pinned"); err != nil {
		t.Fatal(err)
	}
	if got, _ := s.Records(ctx, "r", "pinned"); len(got) != 1 {
		t.Fatalf("pinned session lost its records: %d", len(got))
	}
	if err := s.SetPinned(ctx, "r", "pinned", false); err != nil {
		t.Fatal(err)
	}
	if err := s.Purge(ctx, "r", "pinned"); err != nil {
		t.Fatal(err)
	}
	if got, _ := s.Records(ctx, "r", "pinned"); len(got) != 0 {
		t.Fatalf("unpinned purge kept %d records", len(got))
	}
}

func TestStoreClose_ConcurrentCloseIsSafeAndStoreStaysClosed(t *testing.T) {
	ctx := context.Background()
	s := NewStore(filepath.Join(t.TempDir(), "review.db"))
	if _, err := s.Branches(ctx, "r"); err != nil {
		t.Fatalf("Branches: %v", err)
	}
	var wg sync.WaitGroup
	for i := 0; i < 8; i++ {
		wg.Add(1)
		go func() {
			defer wg.Done()
			if err := s.Close(); err != nil {
				t.Errorf("Close: %v", err)
			}
		}()
	}
	wg.Wait()
	if _, err := s.Branches(ctx, "r"); !errors.Is(err, ErrStoreClosed) {
		t.Fatalf("Branches after Close = %v, want ErrStoreClosed", err)
	}
	if s.reapStop != nil || s.sqlDB != nil {
		t.Fatal("closed store reopened or leaked a reaper")
	}
}

func TestDecompress_RejectsOversizedStreamWithoutFullInflate(t *testing.T) {
	big := make([]byte, 4<<20)
	comp, err := Compress(big)
	if err != nil {
		t.Fatal(err)
	}
	if _, err := Decompress(comp, 10); err == nil {
		t.Fatal("want length mismatch error")
	}
	if _, err := Decompress(comp, MaxSnapshotBytes+1); err == nil {
		t.Fatal("want error for want past MaxSnapshotBytes")
	}
}

// The owner's reply lands between a send's read and its stamp.
func TestMarkSentSkipsCommentRepliedSinceRead(t *testing.T) {
	ctx := context.Background()
	s := newTestStore(t)
	c, err := s.AddComment(ctx, "repo", "main", Comment{Path: "a.txt", Range: LineRange{Start: 1, End: 1}, Body: "note", AnchorSHA: "sha"})
	if err != nil {
		t.Fatal(err)
	}
	read := []SentComment{{ID: c.ID, Body: c.Body}}
	if _, err := s.UserReply(ctx, "repo", "main", c.ID, "and this", time.Now()); err != nil {
		t.Fatal(err)
	}
	stamp := func(sent []SentComment, want int) {
		t.Helper()
		if err := s.MarkSent(ctx, "repo", "main", sent, time.Now()); err != nil {
			t.Fatal(err)
		}
		unsent, err := s.UnsentComments(ctx, "repo", "main")
		if err != nil || len(unsent) != want {
			t.Fatalf("unsent = %d %v, want %d", len(unsent), err, want)
		}
	}
	stamp(read, 1)
	read[0].UserReplies = 1
	stamp(read, 0)
}
