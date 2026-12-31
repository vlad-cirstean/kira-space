package seedhome_test

import "strings"

// fillReview adds the review.db rows the seed's calls do not make.
func fillReview(f *filler) {
	f.t.Helper()
	now, day := f.now, int64(86_400_000)
	session := f.one(`SELECT id FROM review_session LIMIT 1`)
	path := "a.txt"
	// The reply column and the reply table: whichever this version has.
	f.replyExisting()
	f.insert("review_working_file", row{"session_id": session, "path": path, "state": "partial", "head_sha": strings.Repeat("a", 40),
		"reviewed_at": now - day, "content_hash": strings.Repeat("b", 64), "content_kind": "binary", "content_bytes": 3, "line_count": 0})
	f.insert("review_working_range", row{"session_id": session, "path": path, "start_line": 1, "end_line": 2})
	f.insert("review_removed", row{"id": "removed-sample", "session_id": session, "origin": "commit", "path": "gone.txt", "reviewed_at": now - day,
		"reviewed_at_sha": strings.Repeat("c", 40), "snapshot_key": "sample", "content_kind": "binary", "start_line": 1, "end_line": 1,
		"content_bytes": 3, "removed_at": now - day/2})
}

func (f *filler) replyExisting() {
	f.t.Helper()
	first := f.one(`SELECT id FROM review_comment ORDER BY created_at, id LIMIT 1`)
	if f.columns("review_comment")["reply"] {
		f.exec(`UPDATE review_comment SET reply = 'Done in the sample', replied_at = ?, state = 'addressed' WHERE id = ?`, f.now, first)
		return
	}
	f.insert("review_comment_reply", row{"id": "reply-agent", "comment_id": first, "author": "agent", "body": "Done in the sample", "created_at": f.now})
	f.insert("review_comment_reply", row{"id": "reply-user", "comment_id": first, "author": "user", "body": "Thanks", "created_at": f.now + 1})
}
