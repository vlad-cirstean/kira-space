// ProjectionMenu.vue's pure close-time decision, split out for its own spec as grid/menu.ts does.

function setsEqual(a: ReadonlySet<string>, b: ReadonlySet<string>): boolean {
  if (a.size !== b.size) return false;
  for (const v of a) if (!b.has(v)) return false;
  return true;
}

// `undefined` means do not call setProjection; `null` clears it. An untouched close is a no-op:
// fieldNames come from the projected page; `explicitAll` bypasses.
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
