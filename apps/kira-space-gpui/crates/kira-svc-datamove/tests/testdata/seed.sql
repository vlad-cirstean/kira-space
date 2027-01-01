-- Rows of every table of the move, with edge values. Applied with foreign keys off.
-- Rowids have gaps, and equal times whose order is the rowid.

INSERT INTO windows (key, sort_order) VALUES ('w1', 0);
INSERT INTO ade_tasks (id, kind, color, created_at) VALUES ('t1', 'task', 0, 1);

INSERT INTO connections (rowid, id, name, kind, mode, color, sort_order, host, port, database, username, stem,
    throttle_per_sec, mask_correlation_key, created_at, updated_at, options_json, config_json)
  VALUES (5, 'c1', '', 'postgres', 'rw', 'red', 0, NULL, 5432, CAST(x'610062' AS TEXT), CAST(x'ff00fe' AS TEXT),
    'one', 1.5, 'k', 9223372036854775807, 0, '{}', '');
INSERT INTO connections (rowid, id, name, kind, mode, color, created_at, updated_at)
  VALUES (9, 'c2', 'second', 'sqlite', 'ro', 'none', 1, 1);

INSERT INTO connection_filter_history (rowid, id, connection_id, path, used_at, where_text)
  VALUES (3, 'f2', 'c1', 'p', 7, 'a = 1'), (2, 'f1', 'c1', 'p', 7, NULL);
INSERT INTO connection_mask_reviewed (connection_id, column_ref) VALUES ('c1', 't.a');
INSERT INTO connection_mask_rules (id, connection_id, table_name, column_name, mask_kind, created_at, updated_at)
  VALUES ('m1', 'c1', 't', 'a', 'email', 1, 1);
INSERT INTO connection_metadata_cache (rowid, connection_id, path, kind, fetched_at, etag, payload_json)
  VALUES (4, 'c1', 'x', 'tables', 2, NULL, ''), (11, 'c2', 'x', 'tables', 2, '', '{}');
INSERT INTO connection_saved_queries (id, connection_id, path, name, kind, created_at, used_at, body)
  VALUES ('q1', 'c1', 'p', 'n', 'console', 1, NULL, CAST(x'00' AS TEXT));

INSERT INTO api_collections (id, name, sort_order, stem, created_at, updated_at) VALUES ('col', 'c', 0, NULL, 1, 1);
-- The child comes before its parent.
INSERT INTO api_items (rowid, id, collection_id, parent_id, kind, name, sort_order, created_at, updated_at)
  VALUES (1, 'child', 'col', 'dir', 'request', 'r', 0, 1, 1), (7, 'dir', 'col', NULL, 'folder', 'd', 0, 1, 1);
INSERT INTO api_variables (id, collection_id, name, sort_order, is_secret, value, secret_ref, created_at, updated_at)
  VALUES ('v1', 'col', 'plain', 0, 0, 'x', NULL, 1, 1), ('v2', 'col', 'hidden', 1, 1, '', 'ref', 1, 1);
INSERT INTO api_variable_history (rowid, id, variable_id, is_secret, recorded_at, value, secret_value)
  VALUES (2, 'h2', 'v2', 1, 5, '', 'sealed-two'), (1, 'h1', 'v2', 1, 5, '', 'sealed-one');
INSERT INTO api_response_history (id, item_id, tab_id, sent_at, status, elapsed_ms, body_bytes, stored_bytes,
    method, url, status_text, snapshot_json)
  VALUES ('r1', 'child', 'tab1', 1, 200, 1, 0, 0, 'GET', 'u', 'OK', '{}'),
    ('r2', NULL, 'tab2', 1, 200, 1, 0, 0, 'GET', 'u', 'OK', '');
INSERT INTO api_grpc_history (id, item_id, tab_id, called_at, streaming, code, elapsed_ms, message_count,
    message_bytes, stored_bytes, target, method, code_name, snapshot_json)
  VALUES ('g1', NULL, 'tab3', 1, 'unary', 0, 1, 1, 1, 1, 't', 'm', 'OK', '{}');

INSERT INTO environments (id, name, sort_order, is_active, created_at, updated_at) VALUES ('e1', 'e', 0, 1, 1, 1);
INSERT INTO environment_variables (id, environment_id, name, sort_order, created_at, updated_at)
  VALUES ('ev1', 'e1', 'n', 0, 1, 1);
INSERT INTO environment_variable_history (id, variable_id, recorded_at, value) VALUES ('eh1', 'ev1', 1, '');

INSERT INTO ade_db_audit (rowid, id, task_id, call_id, kind, started_ms, ended_ms, session_id, step_id, run_id,
    status, statement)
  VALUES (6, 'a2', 't1', 'a1', 'approval', 3, NULL, 's', 'st', 'r', 'ok', NULL),
    (8, 'a1', 't1', NULL, 'call', 3, 4, 's', 'st', 'r', 'ok', 'select 1');

INSERT INTO secret_values (scope, owner, name, value, updated_ms) VALUES
  ('connection', 'c1', 'password', 'sealed', 1), ('connection-uri', 'c1', 'uri', 'sealed', 1),
  ('variable', 'v2', 'value', CAST(x'ff' AS TEXT), 1), ('script-param', 's', 'p', 'sealed', 1),
  ('agent-credential', 'a', 'k', 'sealed', 1), ('run-mask', 'r', 'm', 'sealed', 1), ('unknown', 'u', 'n', 'x', 1);
INSERT INTO config_last_valid (folder, file, value_json, recorded_at) VALUES
  ('api-collections', 'a', '{}', 1), ('environments', 'b', '{}', 1), ('agent', 'c', '{}', 1), ('repos', 'd', '{}', 1),
  ('unknown', 'e', '{}', 1);
INSERT INTO runner_grants (session_id, kind, token_hash, salt, grant_json) VALUES
  ('s1', 'db', x'0001', x'02', '{}'), ('s1', 'agent', x'0001', x'02', '{}');

-- Rows of the core that point at a connection.
INSERT INTO tabs (rowid, id, window_key, connection_id, sort_order, kind, path, state_json)
  VALUES (2, 'tab1', 'w1', 'c1', 0, 'table', 'p', '{}'), (3, 'tab2', 'w1', NULL, 1, 'api', '', '{}');
INSERT INTO op_log (rowid, id, started_ms, category, kind, status, module, trigger_, source, subject, repo_root,
    repo_name, task_id, parent_id, connection_id)
  VALUES (4, 'o1', 1, 'db', 'query', 'ok', 'm', 't', 's', 'x', '', '', '', '', 'c1');
