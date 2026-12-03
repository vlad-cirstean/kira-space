/**
 * The subset of `commit.detail`'s result that `findChangeInDetail` needs, generic so a caller's
 * `FileChange` passes uncast (B3 forbids importing it).
 */
export interface DetailFileLookup<F extends { readonly path: string }> {
  readonly files: readonly F[];
  readonly parents: readonly string[];
  readonly parentIndex: number;
}

/**
 * Looks `path` up in a fetched `commit.detail`: `undefined`, not a throw, when it is unchanged, so
 * `editor.openDiff`'s `sha`/`fallbackSha` retry needs no exceptions.
 */
export function findChangeInDetail<F extends { readonly path: string }>(
  detail: DetailFileLookup<F>,
  path: string,
): { readonly change: F; readonly baseSha: string | null } | undefined {
  const change = detail.files.find((f) => f.path === path);
  if (!change) return undefined;
  return { change, baseSha: detail.parents[detail.parentIndex] ?? null };
}
