-- One task status replaces the waiting line.
-- v0.5 minor bump: drop the data step.
UPDATE ade_task_events
SET kind = 'status.set',
    data = json_set(json_remove(data, '$.waitingOn'), '$.text', COALESCE(json_extract(data, '$.waitingOn'), ''))
WHERE kind IN ('waiting.set', 'status.set');
DROP INDEX ade_task_events_session;
