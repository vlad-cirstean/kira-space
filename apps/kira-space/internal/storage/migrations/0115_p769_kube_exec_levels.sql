-- P769: per-cluster level for each exec effect. allow runs unasked, prompt asks, deny refuses.
ALTER TABLE kube_clusters ADD COLUMN mcp_exec_read TEXT NOT NULL DEFAULT 'allow' CHECK (mcp_exec_read IN ('allow', 'prompt', 'deny'));
ALTER TABLE kube_clusters ADD COLUMN mcp_exec_write TEXT NOT NULL DEFAULT 'prompt' CHECK (mcp_exec_write IN ('allow', 'prompt', 'deny'));
ALTER TABLE kube_clusters ADD COLUMN mcp_exec_destructive TEXT NOT NULL DEFAULT 'prompt' CHECK (mcp_exec_destructive IN ('allow', 'prompt', 'deny'));
