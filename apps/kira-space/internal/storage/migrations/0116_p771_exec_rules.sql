-- P771: one rule list and one default map for every exec tool. Old API rules become curl rules, the old API
-- default becomes the curl default, and per-cluster exec levels that differ from the built-in kubectl
-- defaults (read allow, write ask, destructive ask) become kubectl rules grouped by effect and action.
-- Every read of a stored leaf is guarded by json_valid. Unreadable rules write a string, which reads as
-- invalid and keeps every exec decision refused (fail closed, as P580).
INSERT INTO settings (key, value)
SELECT 'dbMcp.execDefaults', json_object('curl', json_object('read', d, 'write', d, 'destructive', d))
FROM (
  SELECT CASE WHEN json_valid(value) AND json_type(value) = 'text' AND json_extract(value, '$') IN ('ask', 'deny')
    THEN json_extract(value, '$') ELSE 'deny' END AS d
  FROM settings WHERE key = 'dbMcp.apiDefault'
)
WHERE true
ON CONFLICT (key) DO NOTHING;

WITH
  curl_rules AS (
    SELECT CASE WHEN e.type = 'object' THEN json_object(
        'action', json_extract(e.value, '$.effect'), 'tool', 'curl',
        'verbs', json(json_extract(e.value, '$.methods')),
        'targets', json(json_extract(e.value, '$.hosts')), 'effects', json('["*"]'))
      ELSE json('null') END AS r, e.key AS ord
    FROM settings s, json_each(CASE WHEN json_valid(s.value) AND json_type(s.value) = 'array' THEN s.value ELSE '[]' END) e
    WHERE s.key = 'dbMcp.apiRules'
  ),
  kube AS (
    SELECT 'read' AS effect, 0 AS rank, mcp_exec_read AS level, context FROM kube_clusters
    UNION ALL SELECT 'write', 1, mcp_exec_write, context FROM kube_clusters
    UNION ALL SELECT 'destructive', 2, mcp_exec_destructive, context FROM kube_clusters
  ),
  kube_rules AS (
    SELECT json_object(
        'action', CASE level WHEN 'prompt' THEN 'ask' ELSE level END, 'tool', 'kubectl', 'verbs', json('["*"]'),
        'targets', json_group_array(DISTINCT context), 'effects', json_array(effect)) AS r,
      rank AS ord
    FROM kube
    WHERE NOT ((effect = 'read' AND level = 'allow') OR (effect <> 'read' AND level = 'prompt'))
    GROUP BY effect, level
  ),
  all_rules AS (
    SELECT r, 0 AS g, ord FROM curl_rules
    UNION ALL SELECT r, 1, ord FROM kube_rules
  ),
  bad AS (
    SELECT EXISTS (
      SELECT 1 FROM settings
      WHERE key = 'dbMcp.apiRules' AND NOT (json_valid(value) AND json_type(value) IN ('array', 'null'))
    ) AS yes
  )
INSERT INTO settings (key, value)
SELECT 'dbMcp.execRules',
  CASE WHEN (SELECT yes FROM bad) THEN json_quote('unreadable')
    ELSE (SELECT json_group_array(json(r)) FROM (SELECT r FROM all_rules ORDER BY g, ord)) END
WHERE (SELECT yes FROM bad) OR EXISTS (SELECT 1 FROM all_rules)
ON CONFLICT (key) DO NOTHING;

DELETE FROM settings WHERE key IN ('dbMcp.apiRules', 'dbMcp.apiDefault');

ALTER TABLE kube_clusters DROP COLUMN mcp_exec_read;
ALTER TABLE kube_clusters DROP COLUMN mcp_exec_write;
ALTER TABLE kube_clusters DROP COLUMN mcp_exec_destructive;
