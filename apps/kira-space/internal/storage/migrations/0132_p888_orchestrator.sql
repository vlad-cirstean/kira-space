-- A spawned agent answers to the name the orchestrator gave it.
ALTER TABLE ade_sessions ADD COLUMN name TEXT NOT NULL DEFAULT '';
