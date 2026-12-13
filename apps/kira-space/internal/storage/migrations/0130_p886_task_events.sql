-- Append-only task timeline: what the orchestrator and step agents recorded (step list, step moves,
-- workflow pick, status, messages). Rows never change except delivered_at, set when a message is
-- pasted to its recipient. kind has no CHECK so later kinds need no table rebuild.
CREATE TABLE ade_task_events (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  task_id TEXT NOT NULL REFERENCES ade_tasks (id) ON DELETE CASCADE,
  at INTEGER NOT NULL CHECK (at >= 0),
  kind TEXT NOT NULL CHECK (kind <> ''),
  actor_role TEXT NOT NULL,
  actor_session TEXT NOT NULL DEFAULT '',
  actor_name TEXT NOT NULL DEFAULT '',
  data TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(data)),
  delivered_at INTEGER CHECK (delivered_at IS NULL OR delivered_at >= 0)
) STRICT;

CREATE INDEX ade_task_events_task ON ade_task_events (task_id, at);
