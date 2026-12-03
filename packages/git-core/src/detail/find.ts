/**
 * The subset of `commit.detail`'s result `findChangeInDetail` needs, generic over the file type so
 * a caller's `FileChange` (a `@kira/git-ipc` type; B3 forbids importing it here) passes through
 * uncast.
 */
export interface DetailFileLookup<F extends { readonly path: string }> {
  readonly files: readonly F[];
  readonly parents: readonly string[];
  readonly parentIndex: number;
}

/**
 * Looks `path` up in a fetched `commit.detail` result: `undefined`, not a throw, when it is not a
 * changed file, so `editor.openDiff`'s `sha`/`fallbackSha` retry tries the fallback without
 * exception control flow. Space's `hostHandlers.ts` fetches the detail; only this lookup is shared.
 */
export function findChangeInDetail<F extends { readonly path: string }>(
  detail: DetailFileLookup<F>,
  path: string,
): { readonly change: F; readonly baseSha: string | null } | undefined {
  const change = detail.files.find((f) => f.path === path);
  if (!change) return undefined;
  return { change, baseSha: detail.parents[detail.parentIndex] ?? null };
}
