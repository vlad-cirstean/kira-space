-- Task file writes land without review: drop the settings, held files, pending proof edits and
-- the auto-accept events that only file writes produced.
DELETE FROM settings WHERE key IN ('agent.reviewDetailsEdits', 'agent.rejectStaleDrafts');
UPDATE task_files SET review = 'invalid', problem = 'a held edit was dropped by the update: write the file again'
 WHERE review = 'pending';
DELETE FROM proof_revisions WHERE state = 'pending';
UPDATE proof_sessions SET pending_rev = NULL WHERE pending_rev IS NOT NULL;
DELETE FROM ade_task_events
 WHERE kind = 'auto.undo'
    OR (kind = 'auto.accept' AND COALESCE(json_extract(data, '$.cause'), '') <> 'task.create');
