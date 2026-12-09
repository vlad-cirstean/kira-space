// Pure leaf, so the tree and schema-columns stores and non-store callers (filterTree.ts,
// completion.ts, specs) share one key format without a store instance.
export function rowKey(connectionId: string, path: string): string {
  return `${connectionId}|${path}`;
}
