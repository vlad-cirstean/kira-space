-- Last assistant message of a session's newest Stop or SubagentStop.
ALTER TABLE ade_sessions ADD COLUMN last_message TEXT NOT NULL DEFAULT '';
ALTER TABLE ade_sessions ADD COLUMN last_message_at INTEGER NOT NULL DEFAULT 0 CHECK (last_message_at >= 0);
ALTER TABLE ade_sessions ADD COLUMN last_message_sub INTEGER NOT NULL DEFAULT 0 CHECK (last_message_sub IN (0, 1));
