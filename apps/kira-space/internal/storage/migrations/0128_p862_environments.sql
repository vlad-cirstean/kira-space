-- kira:foreign-keys off
-- Environments leave the Api module: a global environments table, its variables and their history,
-- same ids and sealed values as api_environments and the environment rows of api_variables, so the
-- file stems and secret references keep matching. api_variables rebuilds without environment_id and
-- the dead secret_value column. config_last_valid rows follow the folder rename.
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

CREATE TABLE environment_variable_history (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  variable_id TEXT NOT NULL REFERENCES environment_variables (id) ON DELETE CASCADE,
  is_secret INTEGER NOT NULL DEFAULT 0 CHECK (is_secret IN (0, 1)),
  recorded_at INTEGER NOT NULL CHECK (recorded_at >= 0),
  value TEXT NOT NULL DEFAULT '',
  secret_value TEXT
) STRICT;

CREATE INDEX environment_variable_history_var ON environment_variable_history (variable_id, recorded_at);

INSERT INTO environments (id, name, description, color, stem, sort_order, is_active, created_at, updated_at)
SELECT id, name, description, color, stem, sort_order, is_active, created_at, updated_at FROM api_environments;

INSERT INTO environment_variables (id, environment_id, name, sort_order, is_secret, value, description, secret_ref, created_at, updated_at)
SELECT id, environment_id, name, sort_order, is_secret, value, description,
  CASE WHEN is_secret = 1 THEN secret_ref END, created_at, updated_at
FROM api_variables WHERE environment_id IS NOT NULL;

INSERT INTO environment_variable_history (id, variable_id, is_secret, recorded_at, value, secret_value)
SELECT id, variable_id, is_secret, recorded_at, value, secret_value
FROM api_variable_history WHERE variable_id IN (SELECT id FROM environment_variables);

DELETE FROM api_variable_history WHERE variable_id IN (SELECT id FROM environment_variables);

CREATE TABLE api_variables_new (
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

INSERT INTO api_variables_new (id, collection_id, name, sort_order, is_secret, value, description, secret_ref, created_at, updated_at)
SELECT id, collection_id, name, sort_order, is_secret, value, description,
  CASE WHEN is_secret = 1 THEN secret_ref END, created_at, updated_at
FROM api_variables WHERE collection_id IS NOT NULL;

DROP TABLE api_variables;
ALTER TABLE api_variables_new RENAME TO api_variables;
CREATE INDEX api_variables_collection ON api_variables (collection_id, sort_order);

DROP TABLE api_environments;

UPDATE config_last_valid SET folder = 'environments' WHERE folder = 'api-environments';
