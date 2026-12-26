-- Set when a file has mask rules on a kind without masking, so MCP stays off for it.
ALTER TABLE connections ADD COLUMN mcp_held INTEGER NOT NULL DEFAULT 0 CHECK (mcp_held IN (0, 1));
