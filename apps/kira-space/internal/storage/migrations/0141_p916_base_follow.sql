-- Rows with no chosen base follow git from now on.
UPDATE ade_task_branches SET base_inferred = 1
WHERE archived_at IS NULL AND base = '' AND base_branch_id = '' AND base_pending_from = '';
