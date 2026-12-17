-- Marks a base Kira inferred from git when it adopted a row; any explicit set clears it.
ALTER TABLE ade_task_branches ADD COLUMN base_inferred INTEGER NOT NULL DEFAULT 0;
