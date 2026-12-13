-- Done is a task flag, set when the orchestrator finishes; a finished old-engine task keeps it.
ALTER TABLE ade_tasks ADD COLUMN done_at INTEGER CHECK (done_at IS NULL OR done_at >= 0);

UPDATE ade_tasks SET done_at = CAST(strftime('%s', 'now') AS INTEGER) * 1000 WHERE entry_step_id = 'done';
