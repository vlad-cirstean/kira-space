// ProjectionMenu.vue's pure close-time decision, split out for its own test (document-projection-menu-close.spec.ts) as grid/menu.ts does.

function setsEqual(a: ReadonlySet<string>, b: ReadonlySet<string>): boolean {
  if (a.size !== b.size) return false;
  for (const v of a) if (!b.has(v)) return false;
  return true;
}

// `undefined` means do not call setProjection (untouched close); `null` clears the projection.
// An untouched close is a no-op: fieldNames comes from the already projected page, so equality with the projection is no evidence of intent; `explicitAll` bypasses the skip.
// "Everything" comes only from `explicitAll`; an empty selection resolves to null (Mongo already returns every field, `projection: []` disagreed with the edit gate and badge).
export function nextDocumentProjectionOnClose(
  selected: ReadonlySet<string>,
  initialSelected: ReadonlySet<string>,
  fieldNamesLength: number,
  explicitAll: boolean,
): string[] | null | undefined {
  if (!explicitAll && setsEqual(selected, initialSelected)) {
    return undefined;
  }
  if (selected.size === 0) return null;
  const isEverything = explicitAll && selected.size === fieldNamesLength;
  return isEverything ? null : [...selected];
}
