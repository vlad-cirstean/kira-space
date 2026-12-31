CREATE TABLE review_comment_reply (
  id         TEXT    PRIMARY KEY,
  comment_id TEXT    NOT NULL REFERENCES review_comment(id) ON DELETE CASCADE,
  author     TEXT    NOT NULL CHECK (author IN ('agent', 'user')),
  body       TEXT    NOT NULL,
  created_at INTEGER NOT NULL
);
CREATE INDEX review_comment_reply_comment ON review_comment_reply (comment_id, created_at, id);
-- Replies written before the table; drop at v0.5.
INSERT INTO review_comment_reply (id, comment_id, author, body, created_at)
  SELECT id, id, 'agent', reply, COALESCE(replied_at, created_at) FROM review_comment WHERE reply <> '';
ALTER TABLE review_comment DROP COLUMN reply;
ALTER TABLE review_comment DROP COLUMN replied_at;
