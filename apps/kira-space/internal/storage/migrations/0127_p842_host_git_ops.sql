-- Routed git ops (`kira-git push|pull|fetch`) a host's runner sent to this desktop. A blocked op
-- ended non-zero and needs the user; reason holds git's message. op_id is the runner's own counter,
-- fresh in each runner version's daemon, so runner_ver is part of the key.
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

CREATE INDEX host_git_ops_state ON host_git_ops (host_id, state);
