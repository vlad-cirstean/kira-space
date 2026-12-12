-- A spawned agent answers to the name the orchestrator gave it.
ALTER TABLE ade_sessions ADD COLUMN name TEXT NOT NULL DEFAULT '';

-- Kira no longer runs rebases as agent runs: the orchestrator does them on request.
DELETE FROM ade_logs WHERE kind = 'run' AND id IN (SELECT id FROM ade_runs WHERE purpose = 'rebase');
DELETE FROM ade_sessions WHERE run_id IN (SELECT id FROM ade_runs WHERE purpose = 'rebase');
DELETE FROM ade_runs WHERE purpose = 'rebase';
