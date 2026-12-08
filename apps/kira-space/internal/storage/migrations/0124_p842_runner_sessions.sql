-- Sessions held by a kira-runner. last_seq is the highest journal record the desktop applied and
-- persisted, so a reattach asks for last_seq + 1 and a replayed record is dropped.
CREATE TABLE runner_sessions (
  session_id TEXT NOT NULL PRIMARY KEY CHECK (session_id <> ''),
  host_id TEXT NOT NULL,
  runner_ver TEXT NOT NULL,
  kind TEXT NOT NULL CHECK (kind IN ('pty', 'pipe')),
  owner TEXT NOT NULL,
  last_seq INTEGER NOT NULL DEFAULT 0 CHECK (last_seq >= 0)
) STRICT;

CREATE INDEX runner_sessions_host ON runner_sessions (host_id, runner_ver);
