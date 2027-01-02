-- kira:foreign-keys off
-- The block's tables leave kira.db: their rows are in data.db by now.

-- A row left in one of them fails here, before anything is dropped.
CREATE TEMP TABLE block_left (rows INTEGER NOT NULL CHECK (rows = 0));
INSERT INTO block_left SELECT count(*) FROM ade_db_audit;
INSERT INTO block_left SELECT count(*) FROM api_collections;
INSERT INTO block_left SELECT count(*) FROM api_grpc_history;
INSERT INTO block_left SELECT count(*) FROM api_items;
INSERT INTO block_left SELECT count(*) FROM api_response_history;
INSERT INTO block_left SELECT count(*) FROM api_variable_history;
INSERT INTO block_left SELECT count(*) FROM api_variables;
INSERT INTO block_left SELECT count(*) FROM connection_filter_history;
INSERT INTO block_left SELECT count(*) FROM connection_mask_reviewed;
INSERT INTO block_left SELECT count(*) FROM connection_mask_rules;
INSERT INTO block_left SELECT count(*) FROM connection_metadata_cache;
INSERT INTO block_left SELECT count(*) FROM connection_saved_queries;
INSERT INTO block_left SELECT count(*) FROM connections;
INSERT INTO block_left SELECT count(*) FROM environment_variable_history;
INSERT INTO block_left SELECT count(*) FROM environment_variables;
INSERT INTO block_left SELECT count(*) FROM environments;
DROP TABLE block_left;

CREATE TABLE tabs_new (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  window_key TEXT NOT NULL REFERENCES windows (key) ON DELETE CASCADE,
  connection_id TEXT,
  sort_order INTEGER NOT NULL CHECK (sort_order >= 0),
  active INTEGER NOT NULL DEFAULT 0 CHECK (active IN (0, 1)),
  kind TEXT NOT NULL,
  path TEXT NOT NULL,
  workspace_id TEXT,
  state_json TEXT NOT NULL CHECK (json_valid(state_json))
) STRICT;
INSERT INTO tabs_new (rowid, id, window_key, connection_id, sort_order, active, kind, path, workspace_id, state_json)
  SELECT rowid, id, window_key, connection_id, sort_order, active, kind, path, workspace_id, state_json FROM tabs;
DROP TABLE tabs;
ALTER TABLE tabs_new RENAME TO tabs;
CREATE INDEX tabs_window ON tabs (window_key, sort_order);
CREATE INDEX tabs_connection ON tabs (connection_id);

CREATE TABLE op_log_new (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  started_ms INTEGER NOT NULL CHECK (started_ms >= 0),
  duration_ms INTEGER CHECK (duration_ms IS NULL OR duration_ms >= 0),
  category TEXT NOT NULL,
  kind TEXT NOT NULL,
  status TEXT NOT NULL,
  module TEXT NOT NULL,
  trigger_ TEXT NOT NULL,
  source TEXT NOT NULL,
  subject TEXT NOT NULL,
  repo_root TEXT NOT NULL,
  repo_name TEXT NOT NULL,
  task_id TEXT NOT NULL,
  parent_id TEXT NOT NULL,
  connection_id TEXT,
  tab_id TEXT,
  path TEXT,
  rows INTEGER CHECK (rows IS NULL OR rows >= 0),
  steps_dropped INTEGER NOT NULL DEFAULT 0 CHECK (steps_dropped >= 0),
  background INTEGER NOT NULL DEFAULT 0 CHECK (background IN (0, 1)),
  repeat_count INTEGER NOT NULL DEFAULT 1 CHECK (repeat_count >= 1),
  command_truncated INTEGER NOT NULL DEFAULT 0 CHECK (command_truncated IN (0, 1)),
  command TEXT,
  error TEXT,
  steps_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(steps_json))
) STRICT;
INSERT INTO op_log_new (rowid, id, started_ms, duration_ms, category, kind, status, module, trigger_, source,
    subject, repo_root, repo_name, task_id, parent_id, connection_id, tab_id, path, rows, steps_dropped,
    background, repeat_count, command_truncated, command, error, steps_json)
  SELECT rowid, id, started_ms, duration_ms, category, kind, status, module, trigger_, source,
    subject, repo_root, repo_name, task_id, parent_id, connection_id, tab_id, path, rows, steps_dropped,
    background, repeat_count, command_truncated, command, error, steps_json FROM op_log;
DROP TABLE op_log;
ALTER TABLE op_log_new RENAME TO op_log;
CREATE INDEX op_log_connection ON op_log (connection_id);
CREATE INDEX op_log_started ON op_log (started_ms, id);
CREATE INDEX op_log_category ON op_log (category, started_ms, id);

DROP TABLE ade_db_audit;
DROP TABLE api_variable_history;
DROP TABLE api_variables;
DROP TABLE api_response_history;
DROP TABLE api_grpc_history;
DROP TABLE api_items;
DROP TABLE api_collections;
DROP TABLE environment_variable_history;
DROP TABLE environment_variables;
DROP TABLE environments;
DROP TABLE connection_filter_history;
DROP TABLE connection_mask_reviewed;
DROP TABLE connection_mask_rules;
DROP TABLE connection_metadata_cache;
DROP TABLE connection_saved_queries;
DROP TABLE connections;
