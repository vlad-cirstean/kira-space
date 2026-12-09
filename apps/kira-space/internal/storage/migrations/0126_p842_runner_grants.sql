-- MCP grants of agents that run on a kira-runner. Only the salted hash of a token is stored; the
-- raw token lives in the agent's config file in the host. A restarted desktop registers these again
-- so the token an agent already holds keeps working. session_id is the Kira session or run behind
-- the grant; a grant ends with it.
CREATE TABLE runner_grants (
  session_id TEXT NOT NULL CHECK (session_id <> ''),
  kind TEXT NOT NULL CHECK (kind IN ('agent', 'db')),
  token_hash BLOB NOT NULL,
  salt BLOB NOT NULL,
  grant_json TEXT NOT NULL,
  PRIMARY KEY (session_id, kind, token_hash)
) STRICT;
