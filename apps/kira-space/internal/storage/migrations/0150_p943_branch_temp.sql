-- Temp: an agent branch made beside the task's first row in its repo. Folded on the board.
-- The backfill cannot tell an adopted draft from an added row, so it folds both.
ALTER TABLE ade_task_branches ADD COLUMN temp INTEGER NOT NULL DEFAULT 0 CHECK (temp IN (0, 1));
UPDATE ade_task_branches AS b SET temp = 1
WHERE b.origin = 'agent' AND b.archived_at IS NULL AND EXISTS (
  SELECT 1 FROM ade_task_branches AS o
  WHERE o.task_id = b.task_id AND o.code_repo_id = b.code_repo_id AND o.archived_at IS NULL
    AND o.position < b.position);
