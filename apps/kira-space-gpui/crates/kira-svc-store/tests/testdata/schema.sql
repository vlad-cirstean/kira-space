CREATE TABLE "ade_branch_marks" (
  branch_id TEXT NOT NULL REFERENCES ade_task_branches (id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('target', 'env')),
  name TEXT NOT NULL,
  merged_tip TEXT NOT NULL,
  recorded INTEGER NOT NULL DEFAULT 0 CHECK (recorded IN (0, 1)),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
  PRIMARY KEY (branch_id, kind, name)
) STRICT;

CREATE TABLE "ade_env_state" (
  code_repo_id TEXT NOT NULL REFERENCES code_repos (id) ON DELETE CASCADE,
  env TEXT NOT NULL,
  sha TEXT NOT NULL DEFAULT '',
  prev_sha TEXT NOT NULL DEFAULT '',
  error TEXT NOT NULL DEFAULT '',
  checked_at INTEGER NOT NULL CHECK (checked_at >= 0),
  PRIMARY KEY (code_repo_id, env)
) STRICT;

CREATE TABLE "ade_folders" (
  path TEXT NOT NULL PRIMARY KEY CHECK (path <> ''),
  watch INTEGER NOT NULL DEFAULT 0 CHECK (watch IN (0, 1)),
  hidden INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0, 1))
) STRICT;

CREATE TABLE "ade_log_chunks" (
  kind TEXT NOT NULL,
  id TEXT NOT NULL,
  seq INTEGER NOT NULL CHECK (seq >= 0),
  at INTEGER NOT NULL CHECK (at >= 0),
  stream TEXT NOT NULL CHECK (stream IN ('stdout', 'stderr', 'event')),
  text TEXT NOT NULL,
  PRIMARY KEY (kind, id, seq),
  FOREIGN KEY (kind, id) REFERENCES ade_logs (kind, id) ON DELETE CASCADE
) STRICT;

CREATE TABLE "ade_logs" (
  kind TEXT NOT NULL CHECK (kind IN ('run', 'setup')),
  id TEXT NOT NULL,
  task_id TEXT NOT NULL REFERENCES ade_tasks (id) ON DELETE CASCADE,
  next_seq INTEGER NOT NULL DEFAULT 1 CHECK (next_seq >= 0),
  bytes INTEGER NOT NULL DEFAULT 0 CHECK (bytes >= 0),
  truncated INTEGER NOT NULL DEFAULT 0 CHECK (truncated IN (0, 1)),
  PRIMARY KEY (kind, id)
) STRICT;

CREATE TABLE "ade_repo_config" (
  code_repo_id TEXT NOT NULL PRIMARY KEY REFERENCES code_repos (id) ON DELETE CASCADE,
  source TEXT NOT NULL DEFAULT 'added'
) STRICT;

CREATE TABLE "ade_review_windows" (
  window_key TEXT NOT NULL PRIMARY KEY REFERENCES windows (key) ON DELETE CASCADE,
  task_id TEXT NOT NULL REFERENCES ade_tasks (id) ON DELETE CASCADE,
  branch_id TEXT NOT NULL UNIQUE REFERENCES ade_task_branches (id) ON DELETE CASCADE,
  created_at INTEGER NOT NULL CHECK (created_at >= 0)
) STRICT;

CREATE TABLE "ade_session_sandbox" (
  session_id TEXT NOT NULL PRIMARY KEY REFERENCES ade_sessions (id) ON DELETE CASCADE,
  access TEXT NOT NULL CHECK (access IN ('write', 'read')),
  enforced INTEGER NOT NULL DEFAULT 0 CHECK (enforced IN (0, 1)),
  denial_count INTEGER NOT NULL DEFAULT 0 CHECK (denial_count >= 0),
  reason TEXT NOT NULL DEFAULT '',
  profile TEXT NOT NULL DEFAULT '',
  policy_json TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(policy_json)),
  denials_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(denials_json))
) STRICT;

CREATE TABLE "ade_sessions" (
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
, model TEXT NOT NULL DEFAULT '', effort TEXT NOT NULL DEFAULT '', last_tool TEXT NOT NULL DEFAULT '', last_tool_at INTEGER NOT NULL DEFAULT 0, last_message TEXT NOT NULL DEFAULT '', last_message_at INTEGER NOT NULL DEFAULT 0 CHECK (last_message_at >= 0)) STRICT;

CREATE TABLE "ade_task_artifacts" (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  task_id TEXT NOT NULL REFERENCES ade_tasks (id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('changeRequest', 'issue', 'branch', 'deployment', 'doc', 'link')),
  source TEXT NOT NULL CHECK (source IN ('agent', 'user')),
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
  title TEXT NOT NULL,
  url TEXT NOT NULL DEFAULT '',
  ref TEXT NOT NULL DEFAULT '',
  step_id TEXT NOT NULL DEFAULT '',
  run_id TEXT NOT NULL DEFAULT '',
  session_id TEXT NOT NULL DEFAULT '',
  CHECK (url <> '' OR ref <> '')
) STRICT;

CREATE TABLE "ade_task_branches" (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  task_id TEXT NOT NULL REFERENCES ade_tasks (id) ON DELETE CASCADE,
  code_repo_id TEXT NOT NULL REFERENCES code_repos (id) ON DELETE CASCADE,
  kind TEXT NOT NULL CHECK (kind IN ('mine', 'review', 'parked')),
  origin TEXT NOT NULL DEFAULT '' CHECK (origin IN ('', 'agent')),
  position INTEGER NOT NULL CHECK (position >= 0),
  had_commits INTEGER NOT NULL DEFAULT 0 CHECK (had_commits IN (0, 1)),
  added_at INTEGER NOT NULL CHECK (added_at >= 0),
  merged_at INTEGER CHECK (merged_at IS NULL OR merged_at >= 0),
  archived_at INTEGER CHECK (archived_at IS NULL OR archived_at >= 0),
  name TEXT NOT NULL DEFAULT '',
  base TEXT NOT NULL DEFAULT '',
  queued_after TEXT NOT NULL DEFAULT '',
  base_branch_id TEXT NOT NULL DEFAULT '',
  base_pending_from TEXT NOT NULL DEFAULT '',
  worktree_dir TEXT NOT NULL DEFAULT '',
  cr_number INTEGER CHECK (cr_number IS NULL OR cr_number >= 0),
  cr_title TEXT,
  cr_state TEXT,
  cr_url TEXT,
  review_comments TEXT CHECK (review_comments IS NULL OR json_valid(review_comments))
, adopted INTEGER NOT NULL DEFAULT 0 CHECK (adopted IN (0, 1)), merged_tip TEXT NOT NULL DEFAULT '', base_inferred INTEGER NOT NULL DEFAULT 0, temp INTEGER NOT NULL DEFAULT 0 CHECK (temp IN (0, 1))) STRICT;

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
, sent_at INTEGER NULL, mail_ref TEXT NULL) STRICT;

CREATE TABLE ade_task_found_link_dismissals (
  task_id TEXT NOT NULL REFERENCES ade_tasks (id) ON DELETE CASCADE,
  url TEXT NOT NULL CHECK (url <> ''),
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  PRIMARY KEY (task_id, url)
) STRICT;

CREATE TABLE "ade_task_handovers" (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  task_id TEXT NOT NULL REFERENCES ade_tasks (id) ON DELETE CASCADE,
  source TEXT NOT NULL CHECK (source IN ('agent', 'run', 'user', 'orchestrator', 'pass', 'child')),
  state TEXT NOT NULL CHECK (state IN ('draft', 'handed', 'note')),
  finished INTEGER NOT NULL DEFAULT 0 CHECK (finished IN (0, 1)),
  dismissed INTEGER NOT NULL DEFAULT 0 CHECK (dismissed IN (0, 1)),
  edited INTEGER NOT NULL DEFAULT 0 CHECK (edited IN (0, 1)),
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
  from_step_id TEXT NOT NULL,
  from_step_name TEXT NOT NULL,
  to_step_id TEXT NOT NULL DEFAULT '',
  to_step_name TEXT NOT NULL DEFAULT '',
  session_id TEXT NOT NULL DEFAULT '',
  body TEXT NOT NULL,
  from_task_id TEXT REFERENCES ade_tasks (id) ON DELETE SET NULL
, rel_path TEXT NOT NULL DEFAULT '', target_branch_id TEXT NOT NULL DEFAULT '') STRICT;

CREATE TABLE "ade_task_plan" (
  task_id TEXT NOT NULL PRIMARY KEY REFERENCES ade_tasks (id) ON DELETE CASCADE,
  position INTEGER NOT NULL,
  backlog INTEGER NOT NULL DEFAULT 0 CHECK (backlog IN (0, 1)),
  day TEXT CHECK (day IS NULL OR date(day) = day)
) STRICT;

CREATE TABLE "ade_tasks" (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  kind TEXT NOT NULL CHECK (kind IN ('task', 'review', 'parked')),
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
, sandbox_access TEXT NOT NULL DEFAULT 'off' CHECK (sandbox_access IN ('off', 'read', 'write')), sandbox_harden INTEGER NOT NULL DEFAULT 0 CHECK (sandbox_harden IN (0, 1)), sandbox_network TEXT NOT NULL DEFAULT 'on' CHECK (sandbox_network IN ('on', 'off', 'allowlist')), sandbox_hosts TEXT NOT NULL DEFAULT '[]') STRICT;

CREATE TABLE "ade_tracked_items" (
  task_id TEXT NOT NULL REFERENCES ade_tasks (id) ON DELETE CASCADE,
  item_key TEXT NOT NULL,
  current_json TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(current_json)),
  PRIMARY KEY (task_id, item_key)
) STRICT;

CREATE TABLE "ade_worktree_setup" (
  branch_id TEXT NOT NULL PRIMARY KEY REFERENCES ade_task_branches (id) ON DELETE CASCADE,
  state TEXT NOT NULL CHECK (state IN ('running', 'ready', 'failed')),
  started_at INTEGER NOT NULL CHECK (started_at >= 0),
  finished_at INTEGER CHECK (finished_at IS NULL OR finished_at >= 0),
  exit_code INTEGER,
  note TEXT NOT NULL DEFAULT ''
) STRICT;

CREATE TABLE "code_repos" (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  name TEXT NOT NULL,
  root TEXT NOT NULL,
  repo_id TEXT NOT NULL,
  sort_order INTEGER NOT NULL CHECK (sort_order >= 0),
  color TEXT NOT NULL DEFAULT 'none',
  hidden INTEGER NOT NULL DEFAULT 0 CHECK (hidden IN (0, 1)),
  hidden_rev INTEGER NOT NULL DEFAULT 0 CHECK (hidden_rev >= 0),
  created_at INTEGER NOT NULL CHECK (created_at >= 0)
) STRICT;

CREATE TABLE "config_last_valid" (
  folder TEXT NOT NULL,
  file TEXT NOT NULL,
  value_json TEXT NOT NULL CHECK (json_valid(value_json)),
  recorded_at INTEGER NOT NULL CHECK (recorded_at >= 0),
  PRIMARY KEY (folder, file)
) STRICT, WITHOUT ROWID;

CREATE TABLE "docker_restore_containers" (
  engine_id TEXT NOT NULL REFERENCES docker_restore_engines (engine_id) ON DELETE CASCADE,
  container_id TEXT NOT NULL,
  added_at INTEGER NOT NULL CHECK (added_at >= 0),
  stopped_seen_at INTEGER CHECK (stopped_seen_at IS NULL OR stopped_seen_at >= 0),
  name TEXT NOT NULL,
  image TEXT NOT NULL,
  compose_project TEXT NOT NULL DEFAULT '',
  compose_service TEXT NOT NULL DEFAULT '',
  compose_depends_on TEXT NOT NULL DEFAULT '',
  restart_policy TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (engine_id, container_id)
) STRICT;

CREATE TABLE "docker_restore_engines" (
  engine_id TEXT NOT NULL PRIMARY KEY CHECK (engine_id <> ''),
  state TEXT NOT NULL CHECK (state IN ('tracking', 'pending')),
  boot_at INTEGER NOT NULL CHECK (boot_at >= 0),
  detected_at INTEGER CHECK (detected_at IS NULL OR detected_at >= 0),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
  context TEXT NOT NULL,
  host TEXT NOT NULL,
  boot_id TEXT NOT NULL
) STRICT;

CREATE TABLE "file_handler_previous" (
  ext TEXT NOT NULL PRIMARY KEY CHECK (ext <> ''),
  app_path TEXT NOT NULL,
  bundle_id TEXT NOT NULL,
  saved_at INTEGER NOT NULL CHECK (saved_at >= 0)
) STRICT;

CREATE TABLE "git_host_change_requests" (
  repo_key TEXT NOT NULL,
  number INTEGER NOT NULL CHECK (number >= 0),
  draft INTEGER NOT NULL DEFAULT 0 CHECK (draft IN (0, 1)),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
  synced_at INTEGER NOT NULL CHECK (synced_at >= 0),
  node_id TEXT NOT NULL DEFAULT '',
  head_ref TEXT NOT NULL,
  head_owner TEXT NOT NULL COLLATE NOCASE,
  head_sha TEXT NOT NULL,
  base_ref TEXT NOT NULL,
  state TEXT NOT NULL,
  title TEXT NOT NULL,
  url TEXT NOT NULL,
  review_decision TEXT NOT NULL DEFAULT '',
  checks_state TEXT NOT NULL DEFAULT '',
  mergeable TEXT NOT NULL DEFAULT '', auto_merge INTEGER NOT NULL DEFAULT 0 CHECK (auto_merge IN (0, 1)), comment_count INTEGER, review_count INTEGER,
  PRIMARY KEY (repo_key, number)
) STRICT;

CREATE TABLE "git_host_sync_state" (
  repo_key TEXT NOT NULL PRIMARY KEY CHECK (repo_key <> ''),
  backfill_complete INTEGER NOT NULL DEFAULT 0 CHECK (backfill_complete IN (0, 1)),
  schema_version INTEGER NOT NULL DEFAULT 1 CHECK (schema_version >= 0),
  watermark_updated_at INTEGER NOT NULL DEFAULT 0 CHECK (watermark_updated_at >= 0),
  last_full_sync_at INTEGER NOT NULL DEFAULT 0 CHECK (last_full_sync_at >= 0),
  last_delta_at INTEGER NOT NULL DEFAULT 0 CHECK (last_delta_at >= 0),
  last_checks_at INTEGER NOT NULL DEFAULT 0 CHECK (last_checks_at >= 0),
  updated_at INTEGER NOT NULL DEFAULT 0 CHECK (updated_at >= 0),
  delta_floor INTEGER NOT NULL DEFAULT 0 CHECK (delta_floor >= 0),
  account TEXT NOT NULL,
  etag TEXT NOT NULL DEFAULT '',
  backfill_cursor TEXT NOT NULL DEFAULT ''
) STRICT;

CREATE TABLE host_git_ops (
  host_id TEXT NOT NULL CHECK (host_id <> ''),
  runner_ver TEXT NOT NULL DEFAULT '',
  op_id INTEGER NOT NULL CHECK (op_id > 0),
  op TEXT NOT NULL CHECK (op IN ('push', 'pull', 'fetch')),
  repo_id TEXT NOT NULL,
  branch TEXT NOT NULL DEFAULT '',
  state TEXT NOT NULL CHECK (state IN ('running', 'done', 'blocked')),
  reason TEXT NOT NULL DEFAULT '',
  replayed INTEGER NOT NULL DEFAULT 0 CHECK (replayed IN (0, 1)),
  created_ms INTEGER NOT NULL CHECK (created_ms >= 0),
  done_ms INTEGER NOT NULL DEFAULT 0 CHECK (done_ms >= 0),
  PRIMARY KEY (host_id, runner_ver, op_id)
) STRICT;

CREATE TABLE hosts (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  name TEXT NOT NULL UNIQUE CHECK (length(name) BETWEEN 1 AND 64),
  kind TEXT NOT NULL CHECK (kind = 'docker'),
  image TEXT NOT NULL CHECK (json_valid(image)),
  seed_depth INTEGER CHECK (seed_depth IS NULL OR seed_depth > 0),
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0)
) STRICT;

CREATE TABLE "mobile_devices" (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  label TEXT NOT NULL,
  user_agent TEXT NOT NULL,
  token_hash BLOB NOT NULL,
  token_salt BLOB NOT NULL,
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  last_seen_at INTEGER NOT NULL CHECK (last_seen_at >= 0),
  last_ip TEXT NOT NULL,
  revoked_at INTEGER CHECK (revoked_at IS NULL OR revoked_at >= 0),
  can_write INTEGER NOT NULL DEFAULT 0 CHECK (can_write IN (0, 1)),
  can_agent_input INTEGER NOT NULL DEFAULT 0 CHECK (can_agent_input IN (0, 1)),
  expires_at INTEGER NOT NULL DEFAULT 0 CHECK (expires_at >= 0)
) STRICT;

CREATE TABLE "mobile_trusted_network" (
  id INTEGER PRIMARY KEY CHECK (id = 1),
  subnet TEXT NOT NULL,
  router_ip TEXT NOT NULL,
  router_mac TEXT NOT NULL,
  interface TEXT NOT NULL,
  trusted_at INTEGER NOT NULL CHECK (trusted_at >= 0)
) STRICT;

CREATE TABLE "op_log" (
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

CREATE TABLE "proof_revisions" (
  session_id TEXT NOT NULL REFERENCES proof_sessions (id) ON DELETE CASCADE,
  rev INTEGER NOT NULL CHECK (rev >= 0),
  state TEXT NOT NULL CHECK (state IN ('draft', 'current', 'pending')),
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  closed_at INTEGER CHECK (closed_at IS NULL OR closed_at >= 0),
  draft_id TEXT UNIQUE,
  reason TEXT NOT NULL DEFAULT '', name TEXT NOT NULL DEFAULT '', summary TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (session_id, rev)
) STRICT;

CREATE TABLE "proof_sessions" (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  state TEXT NOT NULL CHECK (state IN ('open', 'closed')),
  current_rev INTEGER CHECK (current_rev IS NULL OR current_rev >= 0),
  pending_rev INTEGER CHECK (pending_rev IS NULL OR pending_rev >= 0),
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  closed_at INTEGER CHECK (closed_at IS NULL OR closed_at >= 0),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
  name TEXT NOT NULL,
  name_key TEXT NOT NULL UNIQUE,
  summary TEXT NOT NULL DEFAULT ''
) STRICT;

CREATE TABLE "proof_steps" (
  session_id TEXT NOT NULL,
  rev INTEGER NOT NULL CHECK (rev >= 0),
  ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
  view TEXT NOT NULL CHECK (view IN ('table', 'document', 'keyvalue', 'markdown', 'image')),
  diff TEXT NOT NULL DEFAULT 'added' CHECK (diff IN ('added', 'unchanged', 'changed')),
  payload_bytes INTEGER NOT NULL CHECK (payload_bytes >= 0),
  origin_ordinal INTEGER CHECK (origin_ordinal IS NULL OR origin_ordinal >= 0),
  description TEXT NOT NULL,
  query TEXT NOT NULL DEFAULT '',
  language TEXT NOT NULL DEFAULT 'text',
  source TEXT NOT NULL DEFAULT '',
  payload BLOB NOT NULL,
  step_key TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (session_id, rev, ordinal),
  FOREIGN KEY (session_id, rev) REFERENCES proof_revisions (session_id, rev) ON DELETE CASCADE
) STRICT;

CREATE TABLE "proof_task_links" (
  session_id TEXT NOT NULL PRIMARY KEY REFERENCES proof_sessions (id) ON DELETE CASCADE,
  task_id TEXT NOT NULL REFERENCES ade_tasks (id) ON DELETE CASCADE,
  source TEXT NOT NULL CHECK (source IN ('agent', 'user')),
  linked_at INTEGER NOT NULL CHECK (linked_at >= 0),
  kira_session_id TEXT NOT NULL DEFAULT '',
  step_id TEXT NOT NULL DEFAULT '',
  step_name TEXT NOT NULL DEFAULT ''
, slug TEXT NOT NULL DEFAULT '') STRICT;

CREATE TABLE "proof_view_state" (
  session_id TEXT NOT NULL,
  rev INTEGER NOT NULL CHECK (rev >= 0),
  ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
  state TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(state)),
  PRIMARY KEY (session_id, rev, ordinal),
  FOREIGN KEY (session_id, rev, ordinal) REFERENCES "proof_steps" (session_id, rev, ordinal) ON DELETE CASCADE
) STRICT;

CREATE TABLE runner_grants (
  session_id TEXT NOT NULL CHECK (session_id <> ''),
  kind TEXT NOT NULL CHECK (kind IN ('agent', 'db')),
  token_hash BLOB NOT NULL,
  salt BLOB NOT NULL,
  grant_json TEXT NOT NULL,
  PRIMARY KEY (session_id, kind, token_hash)
) STRICT;

CREATE TABLE runner_sessions (
  session_id TEXT NOT NULL PRIMARY KEY CHECK (session_id <> ''),
  host_id TEXT NOT NULL,
  runner_ver TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('pty', 'pipe')),
  owner TEXT NOT NULL,
  last_seq INTEGER NOT NULL DEFAULT 0 CHECK (last_seq >= 0)
) STRICT;

CREATE TABLE schema_version (version INTEGER NOT NULL);

CREATE TABLE script_collections (
  name TEXT NOT NULL PRIMARY KEY,
  sort_order INTEGER NOT NULL CHECK (sort_order >= 0)
) STRICT, WITHOUT ROWID;

CREATE TABLE "script_run_logs" (
  run_id TEXT NOT NULL REFERENCES script_runs (id) ON DELETE CASCADE,
  seq INTEGER NOT NULL CHECK (seq >= 0),
  stream TEXT NOT NULL CHECK (stream IN ('stdout', 'stderr', 'event')),
  text TEXT NOT NULL,
  PRIMARY KEY (run_id, seq)
) STRICT;

CREATE TABLE "script_runs" (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  trigger_kind TEXT NOT NULL CHECK (trigger_kind IN ('terminal', 'manual', 'ade', 'scheduled', 'mcp')),
  state TEXT NOT NULL CHECK (state IN ('waiting', 'running', 'done', 'failed', 'cancelled', 'blocked', 'skipped')),
  restore_pending INTEGER NOT NULL DEFAULT 0 CHECK (restore_pending IN (0, 1)),
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  started_at INTEGER CHECK (started_at IS NULL OR started_at >= 0),
  finished_at INTEGER CHECK (finished_at IS NULL OR finished_at >= 0),
  script_id TEXT NOT NULL,
  script_name TEXT NOT NULL,
  color TEXT NOT NULL DEFAULT 'none',
  kind TEXT NOT NULL DEFAULT 'script',
  terminal_id TEXT NOT NULL DEFAULT '',
  cwd TEXT NOT NULL DEFAULT '',
  command TEXT NOT NULL DEFAULT '',
  model TEXT NOT NULL DEFAULT '',
  session_id TEXT NOT NULL DEFAULT '',
  task_id TEXT NOT NULL DEFAULT '',
  task_title TEXT NOT NULL DEFAULT '',
  branch_id TEXT NOT NULL DEFAULT '',
  branch_label TEXT NOT NULL DEFAULT '',
  resume_id TEXT NOT NULL DEFAULT '',
  resumed_from TEXT NOT NULL DEFAULT '',
  provider TEXT NOT NULL DEFAULT 'claude',
  prompt TEXT NOT NULL DEFAULT '',
  params_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(params_json)),
  tools_json TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(tools_json)),
  outcome_json TEXT NOT NULL DEFAULT '' CHECK (outcome_json = '' OR json_valid(outcome_json))
, finish_json TEXT NOT NULL DEFAULT '' CHECK (finish_json = '' OR json_valid(finish_json))) STRICT;

CREATE TABLE scripts (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  kind TEXT NOT NULL DEFAULT 'script' CHECK (kind IN ('script', 'smart')),
  dir_mode TEXT NOT NULL DEFAULT 'kira' CHECK (dir_mode IN ('kira', 'fixed', 'worktree', 'home')),
  use_ade_dir INTEGER NOT NULL DEFAULT 1 CHECK (use_ade_dir IN (0, 1)),
  sort_order INTEGER NOT NULL CHECK (sort_order >= 0),
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
  name TEXT NOT NULL,
  command TEXT NOT NULL,
  working_dir TEXT NOT NULL DEFAULT '',
  color TEXT NOT NULL DEFAULT 'none',
  collection TEXT NOT NULL DEFAULT '',
  schedule_task_id TEXT NOT NULL DEFAULT '',
  schedule_branch_id TEXT NOT NULL DEFAULT '',
  params_json TEXT NOT NULL DEFAULT '[]' CHECK (json_valid(params_json)),
  smart_json TEXT NOT NULL DEFAULT '' CHECK (smart_json = '' OR json_valid(smart_json)),
  schedule_json TEXT NOT NULL DEFAULT '' CHECK (schedule_json = '' OR json_valid(schedule_json)),
  config_json TEXT NOT NULL DEFAULT '' CHECK (config_json = '' OR json_valid(config_json))
) STRICT;

CREATE TABLE "secret_values" (
  scope TEXT NOT NULL,
  owner TEXT NOT NULL,
  name TEXT NOT NULL,
  value TEXT NOT NULL,
  updated_ms INTEGER NOT NULL CHECK (updated_ms >= 0),
  PRIMARY KEY (scope, owner, name)
) STRICT, WITHOUT ROWID;

CREATE TABLE "settings" (
  key TEXT NOT NULL PRIMARY KEY CHECK (key <> ''),
  value TEXT NOT NULL
) STRICT;

CREATE TABLE "tabs" (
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

CREATE TABLE task_file_intents (
  task_id TEXT NOT NULL REFERENCES ade_tasks (id) ON DELETE CASCADE,
  rel_path TEXT NOT NULL CHECK (rel_path <> ''),
  sha256 TEXT NOT NULL,
  writer TEXT NOT NULL,
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  PRIMARY KEY (task_id, rel_path)
) STRICT;

CREATE TABLE task_files (
  task_id TEXT NOT NULL REFERENCES ade_tasks (id) ON DELETE CASCADE,
  rel_path TEXT NOT NULL CHECK (rel_path <> ''),
  kind TEXT NOT NULL,
  size INTEGER NOT NULL DEFAULT 0 CHECK (size >= 0),
  version TEXT NOT NULL DEFAULT '',
  sha256 TEXT NOT NULL DEFAULT '',
  accepted_sha256 TEXT NOT NULL DEFAULT '',
  accepted_by TEXT NOT NULL DEFAULT '',
  accepted_at INTEGER NOT NULL DEFAULT 0 CHECK (accepted_at >= 0),
  review TEXT NOT NULL DEFAULT 'accepted' CHECK (review IN ('accepted', 'pending', 'invalid')),
  problem TEXT NOT NULL DEFAULT '',
  PRIMARY KEY (task_id, rel_path)
) STRICT;

CREATE TABLE "ui_layout" (
  key TEXT NOT NULL PRIMARY KEY CHECK (key <> ''),
  value TEXT NOT NULL
) STRICT;

CREATE TABLE "windows" (
  key TEXT NOT NULL PRIMARY KEY CHECK (key <> ''),
  sort_order INTEGER NOT NULL CHECK (sort_order >= 0),
  mode TEXT NOT NULL DEFAULT 'git',
  bounds_json TEXT CHECK (bounds_json IS NULL OR json_valid(bounds_json))
) STRICT;

CREATE INDEX ade_logs_task ON ade_logs (task_id);

CREATE INDEX ade_review_windows_task ON ade_review_windows (task_id);

CREATE INDEX ade_sessions_running ON ade_sessions (task_id) WHERE state = 'running';

CREATE INDEX ade_sessions_task ON ade_sessions (task_id);

CREATE INDEX ade_task_artifacts_task ON ade_task_artifacts (task_id, created_at);

CREATE UNIQUE INDEX ade_task_artifacts_url ON ade_task_artifacts (task_id, url) WHERE url <> '';

CREATE UNIQUE INDEX ade_task_branches_live_name ON ade_task_branches (code_repo_id, name) WHERE name <> '' AND archived_at IS NULL AND adopted = 0;

CREATE INDEX ade_task_branches_repo ON ade_task_branches (code_repo_id);

CREATE INDEX ade_task_branches_task ON ade_task_branches (task_id);

CREATE INDEX ade_task_events_task ON ade_task_events (task_id, at);

CREATE UNIQUE INDEX ade_task_handovers_draft ON ade_task_handovers (task_id, from_step_id, target_branch_id) WHERE state = 'draft';

CREATE INDEX ade_task_handovers_from_task ON ade_task_handovers (from_task_id) WHERE from_task_id IS NOT NULL;

CREATE INDEX ade_task_handovers_task ON ade_task_handovers (task_id, created_at);

CREATE INDEX ade_tasks_archived ON ade_tasks (archived_at) WHERE archived_at IS NOT NULL;

CREATE INDEX ade_tasks_host ON ade_tasks (host_id) WHERE host_id IS NOT NULL;

CREATE INDEX ade_tasks_parent ON ade_tasks (parent_id) WHERE parent_id IS NOT NULL;

CREATE UNIQUE INDEX code_repos_repo ON code_repos (repo_id);

CREATE INDEX git_host_change_requests_head ON git_host_change_requests (repo_key, head_owner, head_ref, updated_at);

CREATE INDEX git_host_change_requests_open ON git_host_change_requests (repo_key, updated_at) WHERE state = 'open';

CREATE INDEX host_git_ops_state ON host_git_ops (host_id, state);

CREATE INDEX op_log_category ON op_log (category, started_ms, id);

CREATE INDEX op_log_connection ON op_log (connection_id);

CREATE INDEX op_log_started ON op_log (started_ms, id);

CREATE INDEX proof_sessions_closed ON proof_sessions (closed_at);

CREATE UNIQUE INDEX proof_task_links_slug ON proof_task_links (task_id, slug) WHERE slug <> '';

CREATE INDEX proof_task_links_task ON proof_task_links (task_id);

CREATE INDEX runner_sessions_host ON runner_sessions (host_id, runner_ver);

CREATE INDEX script_runs_active ON script_runs (script_id) WHERE state IN ('running', 'waiting');

CREATE INDEX script_runs_created ON script_runs (created_at, id);

CREATE INDEX script_runs_task ON script_runs (task_id, created_at DESC);

CREATE INDEX script_runs_terminal ON script_runs (terminal_id) WHERE state = 'running';

CREATE INDEX tabs_connection ON tabs (connection_id);

CREATE INDEX tabs_window ON tabs (window_key, sort_order);

CREATE INDEX task_files_review ON task_files (task_id, review);

