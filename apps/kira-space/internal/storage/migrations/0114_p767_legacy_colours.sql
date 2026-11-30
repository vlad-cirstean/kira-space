-- Retired identity colours rewrite to the hue they painted as. ade_task_statuses keeps its own
-- 'cyan' status colour.
UPDATE code_repos SET color = CASE color WHEN 'cyan' THEN 'sky' WHEN 'olive' THEN 'lime' ELSE 'blue' END WHERE color IN ('cyan', 'olive', 'indigo');
UPDATE connections SET color = CASE color WHEN 'cyan' THEN 'sky' WHEN 'olive' THEN 'lime' ELSE 'blue' END WHERE color IN ('cyan', 'olive', 'indigo');
UPDATE api_environments SET color = CASE color WHEN 'cyan' THEN 'sky' WHEN 'olive' THEN 'lime' ELSE 'blue' END WHERE color IN ('cyan', 'olive', 'indigo');
UPDATE scripts SET color = CASE color WHEN 'cyan' THEN 'sky' WHEN 'olive' THEN 'lime' ELSE 'blue' END WHERE color IN ('cyan', 'olive', 'indigo');
UPDATE script_runs SET color = CASE color WHEN 'cyan' THEN 'sky' WHEN 'olive' THEN 'lime' ELSE 'blue' END WHERE color IN ('cyan', 'olive', 'indigo');
