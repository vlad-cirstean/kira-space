-- kira:foreign-keys off
-- A task's status is the text of its newest status.set event. Old events name a status by id, so
-- they take the status name; a task whose stored status differs from what its events say gets one
-- migrated event; the status list, its defaults and the three status columns go.
UPDATE ade_task_events
SET data = json_set(data, '$.status', (SELECT substr(s.name, 1, 20) FROM ade_task_statuses s WHERE s.id = json_extract(ade_task_events.data, '$.status')))
WHERE kind = 'status.set'
  AND EXISTS (SELECT 1 FROM ade_task_statuses s WHERE s.id = json_extract(ade_task_events.data, '$.status'));

INSERT INTO ade_task_events (id, task_id, at, kind, actor_role, data)
SELECT lower(hex(randomblob(16))), t.id, CAST(strftime('%s', 'now') AS INTEGER) * 1000, 'status.set',
  CASE t.status_by WHEN 'user' THEN 'user' ELSE 'kira' END,
  json_object('status', substr(s.name, 1, 20), 'reason', 'migrated')
FROM ade_tasks t
JOIN ade_task_statuses s ON s.id = t.status_id
WHERE substr(s.name, 1, 20) <> COALESCE(
  (SELECT json_extract(e.data, '$.status') FROM ade_task_events e WHERE e.task_id = t.id AND e.kind = 'status.set' ORDER BY e.rowid DESC LIMIT 1),
  (SELECT substr(n.name, 1, 20) FROM ade_task_status_defaults d JOIN ade_task_statuses n ON n.id = d.status_id WHERE d.slot = 'new'));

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
  workflow_id TEXT NOT NULL DEFAULT '',
  entry_step_id TEXT NOT NULL DEFAULT '',
  est TEXT NOT NULL DEFAULT '',
  workflow_hash TEXT NOT NULL DEFAULT '',
  since_json TEXT CHECK (since_json IS NULL OR json_valid(since_json)),
  workflow_json TEXT CHECK (workflow_json IS NULL OR json_valid(workflow_json)),
  parent_id TEXT REFERENCES ade_tasks (id) ON DELETE SET NULL,
  host_id TEXT REFERENCES hosts (id) ON DELETE RESTRICT
) STRICT;

INSERT INTO ade_tasks_new (id, kind, color, created_at, archived_at, title, owner, jira_key, jira_url, host_url, workflow_id,
  entry_step_id, est, workflow_hash, since_json, workflow_json, parent_id, host_id)
SELECT id, kind, color, created_at, archived_at, title, owner, jira_key, jira_url, host_url, workflow_id,
  entry_step_id, est, workflow_hash, since_json, workflow_json, parent_id, host_id
FROM ade_tasks;

DROP TABLE ade_tasks;
ALTER TABLE ade_tasks_new RENAME TO ade_tasks;

CREATE INDEX ade_tasks_archived ON ade_tasks (archived_at) WHERE archived_at IS NOT NULL;
CREATE INDEX ade_tasks_host ON ade_tasks (host_id) WHERE host_id IS NOT NULL;
CREATE INDEX ade_tasks_parent ON ade_tasks (parent_id) WHERE parent_id IS NOT NULL;

DROP TABLE ade_task_status_defaults;
DROP TABLE ade_task_statuses;
