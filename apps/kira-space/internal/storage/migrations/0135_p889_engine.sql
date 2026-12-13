-- kira:foreign-keys off
-- The run engine is gone: headless sessions, runs, reviews and run sandboxes with it. A task keeps
-- no workflow; a handover from a run or pass is the agent's.
DELETE FROM ade_log_chunks WHERE kind = 'run';
DELETE FROM ade_logs WHERE kind = 'run';
DELETE FROM ade_session_sandbox WHERE session_id IN (SELECT id FROM ade_sessions WHERE mode = 'headless');
DELETE FROM ade_sessions WHERE mode = 'headless';

DROP TABLE ade_reviews;
DROP TABLE ade_run_sandbox;
DROP TABLE ade_runs;

UPDATE ade_task_handovers SET source = 'agent' WHERE source IN ('run', 'pass');

CREATE TABLE ade_sessions_new (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  task_id TEXT NOT NULL REFERENCES ade_tasks (id) ON DELETE CASCADE CHECK (task_id <> ''),
  mode TEXT NOT NULL DEFAULT 'tui' CHECK (mode = 'tui'),
  state TEXT NOT NULL CHECK (state IN ('running', 'stopped')),
  started_at INTEGER NOT NULL CHECK (started_at >= 0),
  last_active_at INTEGER NOT NULL CHECK (last_active_at >= 0),
  terminal_id TEXT,
  provider TEXT NOT NULL DEFAULT 'claude',
  branch_id TEXT NOT NULL DEFAULT '',
  resumes TEXT NOT NULL DEFAULT '',
  agent_session_id TEXT NOT NULL,
  cwd TEXT NOT NULL,
  unseen_at INTEGER NOT NULL DEFAULT 0 CHECK (unseen_at >= 0),
  restore_pending INTEGER NOT NULL DEFAULT 0,
  restore_working INTEGER NOT NULL DEFAULT 0,
  name TEXT NOT NULL DEFAULT ''
) STRICT;

INSERT INTO ade_sessions_new (id, task_id, mode, state, started_at, last_active_at, terminal_id, provider, branch_id, resumes,
  agent_session_id, cwd, unseen_at, restore_pending, restore_working, name)
SELECT id, task_id, mode, state, started_at, last_active_at, terminal_id, provider, branch_id, resumes,
  agent_session_id, cwd, unseen_at, restore_pending, restore_working, name
FROM ade_sessions;

DROP TABLE ade_sessions;
ALTER TABLE ade_sessions_new RENAME TO ade_sessions;

CREATE INDEX ade_sessions_running ON ade_sessions (task_id) WHERE state = 'running';
CREATE INDEX ade_sessions_task ON ade_sessions (task_id);

CREATE TABLE ade_tasks_new (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  kind TEXT NOT NULL CHECK (kind IN ('task', 'review', 'parked', 'orchestrator')),
  color INTEGER NOT NULL CHECK (color BETWEEN 0 AND 19),
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  archived_at INTEGER CHECK (archived_at IS NULL OR archived_at >= 0),
  title TEXT NOT NULL DEFAULT '',
  owner TEXT NOT NULL DEFAULT '',
  jira_key TEXT NOT NULL DEFAULT '',
  jira_url TEXT NOT NULL DEFAULT '',
  host_url TEXT NOT NULL DEFAULT '',
  est TEXT NOT NULL DEFAULT '',
  parent_id TEXT REFERENCES ade_tasks (id) ON DELETE SET NULL,
  host_id TEXT REFERENCES hosts (id) ON DELETE RESTRICT,
  done_at INTEGER CHECK (done_at IS NULL OR done_at >= 0)
) STRICT;

INSERT INTO ade_tasks_new (id, kind, color, created_at, archived_at, title, owner, jira_key, jira_url, host_url, est,
  parent_id, host_id, done_at)
SELECT id, kind, color, created_at, archived_at, title, owner, jira_key, jira_url, host_url, est,
  parent_id, host_id, done_at
FROM ade_tasks;

DROP TABLE ade_tasks;
ALTER TABLE ade_tasks_new RENAME TO ade_tasks;

CREATE INDEX ade_tasks_archived ON ade_tasks (archived_at) WHERE archived_at IS NOT NULL;
CREATE INDEX ade_tasks_host ON ade_tasks (host_id) WHERE host_id IS NOT NULL;
CREATE INDEX ade_tasks_parent ON ade_tasks (parent_id) WHERE parent_id IS NOT NULL;
