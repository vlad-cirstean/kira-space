-- Docker hosts a task can run in. Local is implicit: no row, and ade_tasks.host_id stays NULL.
-- image is {"kind":"kira-dev"|"custom","base":...,"setupScript":...}.
-- seed_depth NULL is full history.
CREATE TABLE hosts (
  id TEXT NOT NULL PRIMARY KEY CHECK (id <> ''),
  name TEXT NOT NULL UNIQUE CHECK (length(name) BETWEEN 1 AND 64),
  kind TEXT NOT NULL CHECK (kind = 'docker'),
  image TEXT NOT NULL CHECK (json_valid(image)),
  seed_depth INTEGER CHECK (seed_depth IS NULL OR seed_depth > 0),
  created_at INTEGER NOT NULL CHECK (created_at >= 0),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0)
) STRICT;

-- Set at task creation, immutable once the worktree exists. RESTRICT: a host with tasks stays.
ALTER TABLE ade_tasks ADD COLUMN host_id TEXT REFERENCES hosts (id) ON DELETE RESTRICT;
CREATE INDEX ade_tasks_host ON ade_tasks (host_id) WHERE host_id IS NOT NULL;
