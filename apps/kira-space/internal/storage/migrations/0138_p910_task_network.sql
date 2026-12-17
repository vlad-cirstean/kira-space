-- The owner's network choice per task: on keeps every earlier task as it was; hosts is the JSON
-- list of the allowlist mode.
ALTER TABLE ade_tasks ADD COLUMN sandbox_network TEXT NOT NULL DEFAULT 'on' CHECK (sandbox_network IN ('on', 'off', 'allowlist'));
ALTER TABLE ade_tasks ADD COLUMN sandbox_hosts TEXT NOT NULL DEFAULT '[]';
