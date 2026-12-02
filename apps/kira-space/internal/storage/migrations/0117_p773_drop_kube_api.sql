-- P773: the Kubernetes module and the api_request tool are gone; kubectl and curl run through exec.
-- Exposed clusters that ran reads without asking become allow-read kubectl rules, unexposed clusters become
-- deny rules. Review leaves fold into dbMcp.execReview, "never ask" into the curl defaults, apiScripts
-- becomes scripts. Unreadable stored rules (a non-array) are left alone: they keep exec refusing.

INSERT INTO settings (key, value) SELECT 'dbMcp.execRules', '[]'
WHERE EXISTS (SELECT 1 FROM kube_clusters WHERE mcp_enabled = 0 OR mcp_approval = 'allow')
ON CONFLICT (key) DO NOTHING;

UPDATE settings SET value = (
  SELECT json_group_array(json(x)) FROM (
    SELECT e.value AS x, 0 AS g, e.key AS ord FROM json_each(settings.value) e
    UNION ALL
    SELECT json_object('action', 'deny', 'tool', 'kubectl', 'verbs', json('["*"]'),
      'targets', json_array(context), 'effects', json('["*"]')), 1, context
    FROM kube_clusters WHERE mcp_enabled = 0
    UNION ALL
    SELECT json_object('action', 'allow', 'tool', 'kubectl', 'verbs', json('["*"]'),
      'targets', json_array(context), 'effects', json('["read"]')), 2, context
    FROM kube_clusters WHERE mcp_enabled = 1 AND mcp_approval = 'allow'
    ORDER BY 2, 3
  ))
WHERE key = 'dbMcp.execRules' AND json_valid(value) AND json_type(value) = 'array'
  AND EXISTS (SELECT 1 FROM kube_clusters WHERE mcp_enabled = 0 OR mcp_approval = 'allow');

-- Review: a held kubectl read when the module reviewed responses (setting or any cluster), every curl
-- effect when API responses were reviewed.
INSERT INTO settings (key, value) SELECT 'dbMcp.execReview', '{}'
WHERE (
    EXISTS (SELECT 1 FROM settings WHERE key = 'dbMcp.kubeReviewResponses' AND json_valid(value) AND json_extract(value, '$') = 1)
    OR EXISTS (SELECT 1 FROM kube_clusters WHERE mcp_review = 'review')
    OR EXISTS (SELECT 1 FROM settings WHERE key = 'dbMcp.apiReviewResponses' AND json_valid(value) AND json_extract(value, '$') = 1)
  )
  AND NOT EXISTS (SELECT 1 FROM settings WHERE key = 'dbMcp.execReview')
ON CONFLICT (key) DO NOTHING;

UPDATE settings SET value = json_set(value, '$.kubectl', json_set(
    coalesce(json_extract(value, '$.kubectl'), json('{"read":false,"write":false,"destructive":false}')),
    '$.read', json('true')))
WHERE key = 'dbMcp.execReview' AND json_valid(value) AND json_type(value) = 'object'
  AND (EXISTS (SELECT 1 FROM settings WHERE key = 'dbMcp.kubeReviewResponses' AND json_valid(value) AND json_extract(value, '$') = 1)
    OR EXISTS (SELECT 1 FROM kube_clusters WHERE mcp_review = 'review'));

UPDATE settings SET value = json_set(value, '$.curl', json('{"read":true,"write":true,"destructive":true}'))
WHERE key = 'dbMcp.execReview' AND json_valid(value) AND json_type(value) = 'object'
  AND EXISTS (SELECT 1 FROM settings WHERE key = 'dbMcp.apiReviewResponses' AND json_valid(value) AND json_extract(value, '$') = 1);

-- "Never ask" for API requests: curl asks become allows, denies stay.
INSERT INTO settings (key, value) SELECT 'dbMcp.execDefaults', '{}'
WHERE EXISTS (SELECT 1 FROM settings WHERE key = 'dbMcp.apiApproval' AND json_valid(value) AND json_extract(value, '$') = 'never')
  AND NOT EXISTS (SELECT 1 FROM settings WHERE key = 'dbMcp.execDefaults')
ON CONFLICT (key) DO NOTHING;

UPDATE settings SET value = json_set(value, '$.curl', json_object(
    'read', CASE WHEN json_extract(value, '$.curl.read') = 'deny' THEN 'deny' ELSE 'allow' END,
    'write', CASE WHEN json_extract(value, '$.curl.write') = 'deny' THEN 'deny' ELSE 'allow' END,
    'destructive', CASE WHEN json_extract(value, '$.curl.destructive') = 'deny' THEN 'deny' ELSE 'allow' END))
WHERE key = 'dbMcp.execDefaults' AND json_valid(value) AND json_type(value) = 'object'
  AND EXISTS (SELECT 1 FROM settings WHERE key = 'dbMcp.apiApproval' AND json_valid(value) AND json_extract(value, '$') = 'never');

UPDATE settings SET key = 'dbMcp.scripts' WHERE key = 'dbMcp.apiScripts'
  AND NOT EXISTS (SELECT 1 FROM settings WHERE key = 'dbMcp.scripts');
DELETE FROM settings WHERE key IN ('dbMcp.apiScripts', 'dbMcp.apiRequests', 'dbMcp.apiApproval', 'dbMcp.apiReviewResponses', 'dbMcp.kubeReviewResponses');

UPDATE op_log SET kind = 'exec' WHERE kind = 'kubernetes';

DROP TABLE kube_clusters;
