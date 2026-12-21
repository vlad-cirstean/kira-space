-- Last said is the main agent's own Stop text only: clear subagent, suggestion and recap text.
UPDATE ade_sessions SET last_message = '', last_message_at = 0 WHERE last_message_sub = 1;
ALTER TABLE ade_sessions DROP COLUMN last_message_sub;
