-- The block's tables. Names and columns match kira.db's, so one query text works on both files.
-- ade_db_audit.task_id has no foreign key here: tasks live in the core's file.
-- The move from kira.db creates the file from this text too.

CREATE TABLE ade_db_audit (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  task_id TEXT NOT NULL,
  call_id TEXT REFERENCES ade_db_audit (id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('call', 'approval')),
  started_ms INTEGER NOT NULL CHECK (started_ms >= 0),
  ended_ms INTEGER CHECK (ended_ms IS NULL OR ended_ms >= 0),
  statement_len INTEGER NOT NULL DEFAULT 0 CHECK (statement_len >= 0),
  statement_withheld INTEGER NOT NULL DEFAULT 0 CHECK (statement_withheld IN (0, 1)),
  statement_truncated INTEGER NOT NULL DEFAULT 0 CHECK (statement_truncated IN (0, 1)),
  session_id TEXT NOT NULL,
  step_id TEXT NOT NULL,
  run_id TEXT NOT NULL,
  status TEXT NOT NULL,
  tool TEXT NOT NULL DEFAULT '',
  connection_id TEXT,
  connection_name TEXT NOT NULL DEFAULT '',
  mode TEXT NOT NULL DEFAULT '',
  target TEXT NOT NULL DEFAULT '',
  subject TEXT NOT NULL DEFAULT '',
  reason TEXT NOT NULL DEFAULT '',
  stage TEXT NOT NULL DEFAULT '',
  exemption_json TEXT CHECK (exemption_json IS NULL OR json_valid(exemption_json)),
  statement TEXT,
  summary TEXT,
  error TEXT
) STRICT;

CREATE INDEX ade_db_audit_call ON ade_db_audit (call_id) WHERE call_id IS NOT NULL;

CREATE INDEX ade_db_audit_task ON ade_db_audit (task_id, started_ms);

CREATE TABLE api_collections (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  name TEXT NOT NULL,
  sort_order INTEGER NOT NULL CHECK (sort_order >= 0),
  variables_promoted INTEGER NOT NULL DEFAULT 0 CHECK (variables_promoted IN (0, 1)),
  stem TEXT,
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
  origin_json TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(origin_json))
) STRICT;

CREATE UNIQUE INDEX api_collections_stem ON api_collections (stem) WHERE stem IS NOT NULL;

CREATE TABLE api_grpc_history (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  item_id TEXT REFERENCES api_items (id) ON DELETE CASCADE,
  tab_id TEXT NOT NULL,
  scope_key TEXT GENERATED ALWAYS AS (COALESCE(item_id, 'tab:' || tab_id)) VIRTUAL,
  called_at INTEGER NOT NULL CHECK (called_at >= 0),
  streaming TEXT NOT NULL CHECK (streaming IN ('unary', 'server')),
  code INTEGER NOT NULL CHECK (code >= 0),
  elapsed_ms INTEGER NOT NULL CHECK (elapsed_ms >= 0),
  message_count INTEGER NOT NULL CHECK (message_count >= 0),
  message_bytes INTEGER NOT NULL CHECK (message_bytes >= 0),
  stored_bytes INTEGER NOT NULL CHECK (stored_bytes >= 0),
  target TEXT NOT NULL,
  method TEXT NOT NULL,
  environment TEXT NOT NULL DEFAULT '',
  code_name TEXT NOT NULL,
  status_message TEXT NOT NULL DEFAULT '',
  snapshot_json TEXT NOT NULL
) STRICT;

CREATE INDEX api_grpc_history_age ON api_grpc_history (called_at);

CREATE INDEX api_grpc_history_bytes ON api_grpc_history (stored_bytes);

CREATE INDEX api_grpc_history_item ON api_grpc_history (item_id);

CREATE INDEX api_grpc_history_scope ON api_grpc_history (scope_key, called_at);

CREATE INDEX api_grpc_history_tab ON api_grpc_history (tab_id);

CREATE TABLE api_items (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  collection_id TEXT NOT NULL REFERENCES api_collections (id) ON DELETE CASCADE,
  parent_id TEXT REFERENCES api_items (id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('folder', 'request')),
  protocol TEXT NOT NULL DEFAULT 'http' CHECK (protocol IN ('http', 'grpc')),
  name TEXT NOT NULL,
  sort_order INTEGER NOT NULL CHECK (sort_order >= 0),
  method TEXT NOT NULL DEFAULT '',
  url TEXT NOT NULL DEFAULT '',
  item_key TEXT,
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
  request_json TEXT NOT NULL DEFAULT '' CHECK (request_json = '' OR json_valid(request_json)),
  origin_json TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(origin_json))
) STRICT;

CREATE UNIQUE INDEX api_items_key ON api_items (collection_id, item_key) WHERE item_key IS NOT NULL;

CREATE INDEX api_items_parent ON api_items (parent_id);

CREATE INDEX api_items_tree ON api_items (collection_id, parent_id, sort_order);

CREATE TABLE api_response_history (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  item_id TEXT REFERENCES api_items (id) ON DELETE CASCADE,
  tab_id TEXT NOT NULL,
  scope_key TEXT GENERATED ALWAYS AS (COALESCE(item_id, 'tab:' || tab_id)) VIRTUAL,
  sent_at INTEGER NOT NULL CHECK (sent_at >= 0),
  status INTEGER NOT NULL CHECK (status >= 0),
  elapsed_ms INTEGER NOT NULL CHECK (elapsed_ms >= 0),
  body_bytes INTEGER NOT NULL CHECK (body_bytes >= 0),
  stored_bytes INTEGER NOT NULL CHECK (stored_bytes >= 0),
  method TEXT NOT NULL,
  url TEXT NOT NULL,
  environment TEXT NOT NULL DEFAULT '',
  status_text TEXT NOT NULL,
  snapshot_json TEXT NOT NULL
) STRICT;

CREATE INDEX api_response_history_age ON api_response_history (sent_at);

CREATE INDEX api_response_history_bytes ON api_response_history (stored_bytes);

CREATE INDEX api_response_history_item ON api_response_history (item_id);

CREATE INDEX api_response_history_scope ON api_response_history (scope_key, sent_at);

CREATE INDEX api_response_history_tab ON api_response_history (tab_id);

CREATE TABLE api_variable_history (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  variable_id TEXT NOT NULL REFERENCES api_variables (id) ON DELETE CASCADE,
  is_secret INTEGER NOT NULL DEFAULT 0 CHECK (is_secret IN (0, 1)),
  recorded_at INTEGER NOT NULL CHECK (recorded_at >= 0),
  value TEXT NOT NULL DEFAULT '',
  secret_value TEXT
) STRICT;

CREATE INDEX api_variable_history_var ON api_variable_history (variable_id, recorded_at);

CREATE TABLE api_variables (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  collection_id TEXT NOT NULL REFERENCES api_collections (id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  sort_order INTEGER NOT NULL CHECK (sort_order >= 0),
  is_secret INTEGER NOT NULL DEFAULT 0 CHECK (is_secret IN (0, 1)),
  value TEXT NOT NULL DEFAULT '',
  description TEXT NOT NULL DEFAULT '',
  secret_ref TEXT,
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
  CHECK ((is_secret = 0 AND secret_ref IS NULL) OR (is_secret = 1 AND value = ''))
) STRICT;

CREATE INDEX api_variables_collection ON api_variables (collection_id, sort_order);

CREATE TABLE config_last_valid (
  folder TEXT NOT NULL,
  file TEXT NOT NULL,
  value_json TEXT NOT NULL CHECK (json_valid(value_json)),
  recorded_at INTEGER NOT NULL CHECK (recorded_at >= 0),
  PRIMARY KEY (folder, file)
) STRICT, WITHOUT ROWID;

CREATE TABLE connection_filter_history (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  connection_id TEXT NOT NULL REFERENCES connections (id) ON DELETE CASCADE,
  path TEXT NOT NULL,
  used_at INTEGER NOT NULL CHECK (used_at >= 0),
  where_text TEXT,
  order_by_json TEXT CHECK (order_by_json IS NULL OR json_valid(order_by_json))
) STRICT;

CREATE INDEX connection_filter_history_target ON connection_filter_history (connection_id, path, used_at);

CREATE TABLE connection_mask_reviewed (
  connection_id TEXT NOT NULL REFERENCES connections (id) ON DELETE CASCADE,
  column_ref TEXT NOT NULL,
  PRIMARY KEY (connection_id, column_ref)
) STRICT;

CREATE TABLE connection_mask_rules (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  connection_id TEXT NOT NULL REFERENCES connections (id) ON DELETE CASCADE,
  table_name TEXT NOT NULL,
  column_name TEXT NOT NULL,
  mask_kind TEXT NOT NULL CHECK (mask_kind IN ('name', 'email', 'text', 'number', 'date', 'redact')),
  keep_hint INTEGER NOT NULL DEFAULT 1 CHECK (keep_hint IN (0, 1)),
  correlate INTEGER NOT NULL DEFAULT 1 CHECK (correlate IN (0, 1)),
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0)
) STRICT;

CREATE UNIQUE INDEX connection_mask_rules_unique ON connection_mask_rules (connection_id, lower(table_name), lower(column_name));

CREATE TABLE connection_metadata_cache (
  connection_id TEXT NOT NULL REFERENCES connections (id) ON DELETE CASCADE,
  path TEXT NOT NULL,
  kind TEXT NOT NULL,
  fetched_at INTEGER NOT NULL CHECK (fetched_at >= 0),
  etag TEXT,
  payload_json TEXT NOT NULL
) STRICT;

CREATE UNIQUE INDEX connection_metadata_cache_path ON connection_metadata_cache (connection_id, path);

CREATE TABLE connection_saved_queries (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  connection_id TEXT NOT NULL REFERENCES connections (id) ON DELETE CASCADE,
  path TEXT NOT NULL,
  name TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('filter', 'console')),
  pinned INTEGER NOT NULL DEFAULT 0 CHECK (pinned IN (0, 1)),
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  used_at INTEGER CHECK (used_at IS NULL OR used_at >= 0),
  body TEXT NOT NULL
) STRICT;

CREATE INDEX connection_saved_queries_path ON connection_saved_queries (connection_id, path, kind, pinned DESC, used_at DESC, name);

CREATE TABLE connections (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  name TEXT NOT NULL,
  kind TEXT NOT NULL,
  mode TEXT NOT NULL,
  color TEXT NOT NULL,
  sort_order INTEGER NOT NULL DEFAULT 0 CHECK (sort_order >= 0),
  read_only INTEGER NOT NULL DEFAULT 0 CHECK (read_only IN (0, 1)),
  host TEXT,
  port INTEGER CHECK (port IS NULL OR port BETWEEN 1 AND 65535),
  database TEXT,
  username TEXT,
  stem TEXT,
  preconnect TEXT,
  preconnect_sidecar INTEGER NOT NULL DEFAULT 0 CHECK (preconnect_sidecar IN (0, 1)),
  preconnect_delay_sec INTEGER NOT NULL DEFAULT 0 CHECK (preconnect_delay_sec >= 0),
  auto_explain INTEGER NOT NULL DEFAULT 0 CHECK (auto_explain IN (0, 1)),
  throttle_per_sec REAL NOT NULL DEFAULT 0 CHECK (throttle_per_sec >= 0),
  mcp_enabled INTEGER NOT NULL DEFAULT 0 CHECK (mcp_enabled IN (0, 1)),
  mcp_auto_explain INTEGER NOT NULL DEFAULT 1 CHECK (mcp_auto_explain IN (0, 1)),
  mcp_read_mode TEXT NOT NULL DEFAULT 'allow' CHECK (mcp_read_mode IN ('deny', 'allow', 'prompt')),
  mcp_write_mode TEXT NOT NULL DEFAULT 'prompt' CHECK (mcp_write_mode IN ('deny', 'allow', 'prompt')),
  mcp_ddl_mode TEXT NOT NULL DEFAULT 'deny' CHECK (mcp_ddl_mode IN ('deny', 'allow', 'prompt')),
  mcp_masked_mode TEXT NOT NULL DEFAULT 'inherit' CHECK (mcp_masked_mode IN ('inherit', 'deny', 'allow', 'prompt')),
  mcp_review_read TEXT NOT NULL DEFAULT 'inherit' CHECK (mcp_review_read IN ('inherit', 'review', 'send')),
  mcp_review_write TEXT NOT NULL DEFAULT 'inherit' CHECK (mcp_review_write IN ('inherit', 'review', 'send')),
  mcp_review_ddl TEXT NOT NULL DEFAULT 'inherit' CHECK (mcp_review_ddl IN ('inherit', 'review', 'send')),
  mcp_review_masked TEXT NOT NULL DEFAULT 'inherit' CHECK (mcp_review_masked IN ('inherit', 'review', 'send')),
  mcp_statement_timeout_sec INTEGER NOT NULL DEFAULT 10 CHECK (mcp_statement_timeout_sec >= 0),
  mask_review_on INTEGER NOT NULL DEFAULT 0 CHECK (mask_review_on IN (0, 1)),
  mask_correlation_key TEXT NOT NULL DEFAULT '',
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
  mcp_description TEXT NOT NULL DEFAULT '',
  options_json TEXT CHECK (options_json IS NULL OR json_valid(options_json)),
  mcp_tables_json TEXT CHECK (mcp_tables_json IS NULL OR json_valid(mcp_tables_json)),
  config_json TEXT NOT NULL DEFAULT '' CHECK (config_json = '' OR json_valid(config_json)),
  explain_threshold_rows INTEGER NOT NULL DEFAULT 0 CHECK (explain_threshold_rows >= 0),
  mcp_held INTEGER NOT NULL DEFAULT 0 CHECK (mcp_held IN (0, 1)),
  mcp_queries_hold INTEGER NOT NULL DEFAULT 0 CHECK (mcp_queries_hold IN (0, 1, 2))
) STRICT;

CREATE UNIQUE INDEX connections_stem ON connections (stem) WHERE stem IS NOT NULL;

CREATE TABLE environment_variable_history (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  variable_id TEXT NOT NULL REFERENCES environment_variables (id) ON DELETE CASCADE,
  is_secret INTEGER NOT NULL DEFAULT 0 CHECK (is_secret IN (0, 1)),
  recorded_at INTEGER NOT NULL CHECK (recorded_at >= 0),
  value TEXT NOT NULL DEFAULT '',
  secret_value TEXT
) STRICT;

CREATE INDEX environment_variable_history_var ON environment_variable_history (variable_id, recorded_at);

CREATE TABLE environment_variables (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  environment_id TEXT NOT NULL REFERENCES environments (id) ON DELETE CASCADE,
  name TEXT NOT NULL,
  sort_order INTEGER NOT NULL CHECK (sort_order >= 0),
  is_secret INTEGER NOT NULL DEFAULT 0 CHECK (is_secret IN (0, 1)),
  value TEXT NOT NULL DEFAULT '',
  description TEXT NOT NULL DEFAULT '',
  secret_ref TEXT,
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
  CHECK ((is_secret = 0 AND secret_ref IS NULL) OR (is_secret = 1 AND value = ''))
) STRICT;

CREATE INDEX environment_variables_environment ON environment_variables (environment_id, sort_order);

CREATE TABLE environments (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  name TEXT NOT NULL,
  description TEXT NOT NULL DEFAULT '',
  color TEXT NOT NULL DEFAULT 'none',
  stem TEXT,
  sort_order INTEGER NOT NULL CHECK (sort_order >= 0),
  is_active INTEGER NOT NULL DEFAULT 0 CHECK (is_active IN (0, 1)),
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0)
) STRICT;

CREATE UNIQUE INDEX environments_active ON environments (is_active) WHERE is_active = 1;

CREATE UNIQUE INDEX environments_stem ON environments (stem) WHERE stem IS NOT NULL;

CREATE TABLE runner_grants (
  session_id TEXT NOT NULL CHECK (session_id <> ''),
  kind TEXT NOT NULL CHECK (kind IN ('agent', 'db')),
  token_hash BLOB NOT NULL,
  salt BLOB NOT NULL,
  grant_json TEXT NOT NULL,
  PRIMARY KEY (session_id, kind, token_hash)
) STRICT;

CREATE TABLE secret_values (
  scope TEXT NOT NULL,
  owner TEXT NOT NULL,
  name TEXT NOT NULL,
  value TEXT NOT NULL,
  updated_ms INTEGER NOT NULL CHECK (updated_ms >= 0),
  PRIMARY KEY (scope, owner, name)
) STRICT, WITHOUT ROWID;
