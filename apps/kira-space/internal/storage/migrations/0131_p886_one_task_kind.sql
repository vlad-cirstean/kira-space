-- One task kind: the orchestrator is a role of the task's own agent session, not a kind. The later
-- ade_tasks rebuilds drop the value from the CHECK.
UPDATE ade_tasks SET kind = 'task' WHERE kind = 'orchestrator';
