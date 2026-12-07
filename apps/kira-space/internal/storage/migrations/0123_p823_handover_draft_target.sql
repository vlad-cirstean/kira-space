-- An each-repo step leaves one draft per run branch: the open-draft key gains the target branch.
-- Existing drafts keep '' (the plain, untargeted draft).
ALTER TABLE ade_task_handovers ADD COLUMN target_branch_id TEXT NOT NULL DEFAULT '';
DROP INDEX ade_task_handovers_draft;
CREATE UNIQUE INDEX ade_task_handovers_draft ON ade_task_handovers (task_id, from_step_id, target_branch_id) WHERE state = 'draft';
