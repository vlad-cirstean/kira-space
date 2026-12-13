-- A spawned agent keeps its model and effort, so Take over resumes it on them.
ALTER TABLE ade_sessions ADD COLUMN model TEXT NOT NULL DEFAULT '';
ALTER TABLE ade_sessions ADD COLUMN effort TEXT NOT NULL DEFAULT '';
