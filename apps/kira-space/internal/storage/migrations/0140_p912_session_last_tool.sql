-- The last tool name a session ran, flushed at turn end, session end and stop.
ALTER TABLE ade_sessions ADD COLUMN last_tool TEXT NOT NULL DEFAULT '';
ALTER TABLE ade_sessions ADD COLUMN last_tool_at INTEGER NOT NULL DEFAULT 0;
