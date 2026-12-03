-- P794: the chart and diagram proof views become the markdown view. A diagram becomes one mermaid
-- fence; a chart becomes a table (at most 1000 points) with a note, a pie a two-column table.
-- SQLite cannot alter a CHECK, so rebuild children first with foreign keys on, as 0092 did.
-- Payloads are read as TEXT (a BLOB argument would be read as JSONB) and invalid JSON falls back.

CREATE TEMP TABLE p794_src AS
SELECT session_id, rev, ordinal, view,
  CASE WHEN json_valid(CAST(payload AS TEXT)) THEN CAST(payload AS TEXT) ELSE '{}' END AS p,
  json_valid(CAST(payload AS TEXT)) AS ok
FROM proof_steps WHERE view IN ('chart', 'diagram');

CREATE TEMP TABLE p794_text (session_id TEXT, rev INTEGER, ordinal INTEGER, text TEXT);

INSERT INTO p794_text
SELECT s.session_id, s.rev, s.ordinal,
  CASE WHEN instr(json_extract(s.p, '$.source'), '```') > 0 THEN '~~~~' ELSE '```' END || 'mermaid' || char(10) ||
  json_extract(s.p, '$.source') || char(10) ||
  CASE WHEN instr(json_extract(s.p, '$.source'), '```') > 0 THEN '~~~~' ELSE '```' END
FROM p794_src s
WHERE s.ok AND s.view = 'diagram' AND json_type(s.p, '$.source') = 'text';

-- Cartesian points, escaped for table cells (\ and | escaped, LF to space), numbered per step.
CREATE TEMP TABLE p794_pts AS
SELECT s.session_id AS session_id, s.rev AS rev, s.ordinal AS ordinal,
  row_number() OVER (PARTITION BY s.session_id, s.rev, s.ordinal ORDER BY se.key, pt.key) AS rn,
  replace(replace(replace(coalesce(json_extract(se.value, '$.name'), ''), '\', '\\'), '|', '\|'), char(10), ' ') AS series,
  CASE json_type(pt.value, '$[0]')
    WHEN 'text' THEN replace(replace(replace(json_extract(pt.value, '$[0]'), '\', '\\'), '|', '\|'), char(10), ' ')
    WHEN 'null' THEN ''
    ELSE CASE WHEN json_extract(s.p, '$.x.type') = 'time'
      THEN strftime('%Y-%m-%d %H:%M:%f', json_extract(pt.value, '$[0]') / 1000.0, 'unixepoch') || ' UTC'
      ELSE CAST(json_extract(pt.value, '$[0]') AS TEXT) END
  END AS x,
  CASE json_type(pt.value, '$[1]') WHEN 'null' THEN '' ELSE CAST(json_extract(pt.value, '$[1]') AS TEXT) END AS y
FROM p794_src s, json_each(s.p, '$.series') se, json_each(se.value, '$.points') pt
WHERE s.ok AND s.view = 'chart' AND json_extract(s.p, '$.type') IS NOT 'pie';

INSERT INTO p794_text
SELECT s.session_id, s.rev, s.ordinal,
  'Converted from a ' || json_extract(s.p, '$.type') || ' chart.' || char(10) || char(10) ||
  '| series | ' || replace(replace(replace(coalesce(nullif(json_extract(s.p, '$.x.name'), ''), 'x'), '\', '\\'), '|', '\|'), char(10), ' ') ||
  ' | ' || replace(replace(replace(coalesce(nullif(json_extract(s.p, '$.y.name'), ''), 'y'), '\', '\\'), '|', '\|'), char(10), ' ') ||
  CASE WHEN coalesce(json_extract(s.p, '$.y.unit'), '') <> ''
    THEN ' (' || replace(replace(replace(json_extract(s.p, '$.y.unit'), '\', '\\'), '|', '\|'), char(10), ' ') || ')'
    ELSE '' END ||
  ' |' || char(10) || '| --- | --- | --- |' ||
  coalesce((SELECT group_concat(char(10) || '| ' || q.series || ' | ' || coalesce(q.x, '') || ' | ' || coalesce(q.y, '') || ' |', '' ORDER BY q.rn)
    FROM p794_pts q WHERE q.session_id = s.session_id AND q.rev = s.rev AND q.ordinal = s.ordinal AND q.rn <= 1000), '') ||
  CASE WHEN (SELECT count(*) FROM p794_pts q WHERE q.session_id = s.session_id AND q.rev = s.rev AND q.ordinal = s.ordinal) > 1000
    THEN char(10) || char(10) || 'First 1000 of ' ||
      (SELECT count(*) FROM p794_pts q WHERE q.session_id = s.session_id AND q.rev = s.rev AND q.ordinal = s.ordinal) || ' points.'
    ELSE '' END
FROM p794_src s
WHERE s.ok AND s.view = 'chart' AND json_extract(s.p, '$.type') IS NOT 'pie';

INSERT INTO p794_text
SELECT s.session_id, s.rev, s.ordinal,
  'Converted from a pie chart.' || char(10) || char(10) ||
  '| slice | value' ||
  CASE WHEN coalesce(json_extract(s.p, '$.unit'), '') <> ''
    THEN ' (' || replace(replace(replace(json_extract(s.p, '$.unit'), '\', '\\'), '|', '\|'), char(10), ' ') || ')'
    ELSE '' END ||
  ' |' || char(10) || '| --- | --- |' ||
  coalesce((SELECT group_concat(char(10) || '| ' ||
      replace(replace(replace(coalesce(json_extract(sl.value, '$.name'), ''), '\', '\\'), '|', '\|'), char(10), ' ') || ' | ' ||
      coalesce(CAST(json_extract(sl.value, '$.value') AS TEXT), '') || ' |', '' ORDER BY sl.key)
    FROM json_each(s.p, '$.slices') sl), '')
FROM p794_src s
WHERE s.ok AND s.view = 'chart' AND json_extract(s.p, '$.type') = 'pie';

-- Final payloads, JSON-encoded as the Go side writes them (< > & and U+2028/9 escaped).
CREATE TEMP TABLE p794_final AS
SELECT s.session_id AS session_id, s.rev AS rev, s.ordinal AS ordinal,
  CAST(replace(replace(replace(replace(replace(
    json_object('text', coalesce(t.text, 'This step could not be converted.')),
    '<', char(92) || 'u003c'), '>', char(92) || 'u003e'), '&', char(92) || 'u0026'), char(8232), char(92) || 'u2028'), char(8233), char(92) || 'u2029') AS BLOB) AS payload
FROM p794_src s LEFT JOIN p794_text t
  ON t.session_id = s.session_id AND t.rev = s.rev AND t.ordinal = s.ordinal;

CREATE TABLE proof_steps_new (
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

INSERT INTO proof_steps_new (session_id, rev, ordinal, view, diff, payload_bytes, origin_ordinal, description, query, language, source, payload, step_key)
SELECT p.session_id, p.rev, p.ordinal,
  CASE WHEN f.payload IS NULL THEN p.view ELSE 'markdown' END,
  p.diff,
  CASE WHEN f.payload IS NULL THEN p.payload_bytes ELSE length(f.payload) END,
  p.origin_ordinal, p.description, p.query, p.language, p.source,
  coalesce(f.payload, p.payload),
  p.step_key
FROM proof_steps p
LEFT JOIN p794_final f ON f.session_id = p.session_id AND f.rev = p.rev AND f.ordinal = p.ordinal;

CREATE TABLE proof_view_state_new (
  session_id TEXT NOT NULL,
  rev INTEGER NOT NULL CHECK (rev >= 0),
  ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
  updated_at INTEGER NOT NULL CHECK (updated_at >= 0),
  state TEXT NOT NULL DEFAULT '{}' CHECK (json_valid(state)),
  PRIMARY KEY (session_id, rev, ordinal),
  FOREIGN KEY (session_id, rev, ordinal) REFERENCES proof_steps_new (session_id, rev, ordinal) ON DELETE CASCADE
) STRICT;

INSERT INTO proof_view_state_new (session_id, rev, ordinal, updated_at, state)
SELECT session_id, rev, ordinal, updated_at, json_remove(state, '$.chart') FROM proof_view_state;

DROP TABLE proof_view_state;
DROP TABLE proof_steps;
ALTER TABLE proof_steps_new RENAME TO proof_steps;
ALTER TABLE proof_view_state_new RENAME TO proof_view_state;

DROP TABLE p794_final;
DROP TABLE p794_pts;
DROP TABLE p794_text;
DROP TABLE p794_src;
