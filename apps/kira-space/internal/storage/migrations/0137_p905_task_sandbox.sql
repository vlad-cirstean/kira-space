-- The sandbox is the owner's per-task choice. Every stored session sandbox came from an
-- agent-chosen spawn sandbox the owner never made; a resume reads the task's setting.
ALTER TABLE ade_tasks ADD COLUMN sandbox_access TEXT NOT NULL DEFAULT 'off' CHECK (sandbox_access IN ('off', 'read', 'write'));
ALTER TABLE ade_tasks ADD COLUMN sandbox_harden INTEGER NOT NULL DEFAULT 0 CHECK (sandbox_harden IN (0, 1));
DELETE FROM ade_session_sandbox;
