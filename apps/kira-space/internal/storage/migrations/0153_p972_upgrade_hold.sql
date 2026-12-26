-- v0.5 minor bump: drop mcp_held, mcp_queries_hold and these data steps.
ALTER TABLE connections ADD COLUMN mcp_queries_hold INTEGER NOT NULL DEFAULT 0 CHECK (mcp_queries_hold IN (0, 1, 2));

-- Kinds without masking: a connection with mask rules has MCP off until the user decides.
UPDATE connections SET mcp_enabled = 0, mcp_held = 1
WHERE kind IN ('redis', 's3', 'kafka', 'sqs') AND mcp_enabled = 1
  AND EXISTS (SELECT 1 FROM connection_mask_rules m WHERE m.connection_id = connections.id);

-- Query modes on a restricted connection were bounded by statement parsers that are gone. They are
-- turned off; browse keeps the access it inherited from read, except on MongoDB with mask rules,
-- where masked reads were refused.
UPDATE connections SET
  mcp_masked_mode = CASE WHEN mcp_masked_mode = 'inherit'
      AND NOT (kind = 'mongodb' AND EXISTS (SELECT 1 FROM connection_mask_rules m WHERE m.connection_id = connections.id))
    THEN mcp_read_mode ELSE mcp_masked_mode END,
  mcp_read_mode = 'deny', mcp_write_mode = 'deny', mcp_ddl_mode = 'deny', mcp_queries_hold = 1
WHERE kind IN ('postgres', 'mysql', 'mariadb', 'sqlite', 'clickhouse', 'mongodb')
  AND (mcp_read_mode <> 'deny' OR mcp_write_mode <> 'deny' OR mcp_ddl_mode <> 'deny')
  AND (mcp_tables_json IS NOT NULL OR mask_review_on = 1
    OR EXISTS (SELECT 1 FROM connection_mask_rules m WHERE m.connection_id = connections.id));
