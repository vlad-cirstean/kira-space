package gitreview

import (
	"context"
	"path/filepath"
	"testing"

	"github.com/kirathecat/kira-studio/apps/kira-space/internal/gitreview/migrations"
	"github.com/kirathecat/kira-studio/internal/sqlitex"
)

// A version 8 file keeps its one reply per comment as the first entry of the new reply list.
func TestMigrateCopiesReplies(t *testing.T) {
	path := filepath.Join(t.TempDir(), "review.db")
	db, err := sqlitex.Open(path)
	if err != nil {
		t.Fatal(err)
	}
	steps, err := migrations.All()
	if err != nil {
		t.Fatal(err)
	}
	if err := sqlitex.Migrate(db, steps[:1]); err != nil {
		t.Fatal(err)
	}
	if _, err := db.Exec(`
		INSERT INTO review_session (id, repo_id, branch, created_at, last_used_at) VALUES (1, 'r', 'b', 1, 32503680000000);
		INSERT INTO review_comment (id, session_id, path, start_line, end_line, body, anchor_sha, anchor_blob_oid, created_at, reply, replied_at)
		VALUES ('answered', 1, 'a', 1, 1, 'why?', 's', 'o', 5, 'because', 7), ('plain', 1, 'a', 2, 2, 'fix', 's', 'o', 6, '', NULL);
	`); err != nil {
		t.Fatal(err)
	}
	if err := db.Close(); err != nil {
		t.Fatal(err)
	}

	s := NewStore(path)
	t.Cleanup(func() { _ = s.Close() })
	got, err := s.Comments(context.Background(), "r", "b")
	if err != nil {
		t.Fatal(err)
	}
	want := Reply{ID: "answered", Author: AuthorAgent, Body: "because"}
	if len(got) != 2 || len(got[0].Replies) != 1 || len(got[1].Replies) != 0 {
		t.Fatalf("comments = %+v", got)
	}
	r := got[0].Replies[0]
	if r.ID != want.ID || r.Author != want.Author || r.Body != want.Body || r.At.UnixMilli() != 7 {
		t.Fatalf("reply = %+v, want %+v at 7", r, want)
	}
}
