-- One task kind: the orchestrator is a role of the task's own agent session, not a kind. The CHECK
-- keeps the retired value until the next ade_tasks rebuild; Go never writes it.
UPDATE ade_tasks SET kind = 'task' WHERE kind = 'orchestrator';
