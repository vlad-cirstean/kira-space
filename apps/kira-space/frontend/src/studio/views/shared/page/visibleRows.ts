import { registerTabRuntimeCleanup } from '@workbench/state/tabRuntime';

// A tab's visible page-row window, reported by the rendering view and read by runSearch as the scan's priority window. Distinct from the page module's
// setVisibleWindow, which prunes a decode cache by page. A plain object: only read when a scan starts.
const visibleRows: Record<string, { from: number; to: number }> = {};

/** First and one-past-last page row of the rendered virtual items, or null when none is rendered or an index is out of range.
 * `rowIndices` is ascending but may be non-contiguous (filtering). */
export function pageRowWindow(
  items: readonly { index: number }[],
  rowIndices: readonly number[],
): { from: number; to: number } | null {
  if (items.length === 0) return null;
  const from = rowIndices[items[0].index];
  const to = rowIndices[items[items.length - 1].index];
  if (from === undefined || to === undefined) return null;
  return { from, to: to + 1 };
}

/** Search priority (keyed by tab) plus decode-cache prune (keyed by page scope). */
export function reportVisibleWindow(
  scope: string,
  from: number,
  to: number,
  setVisibleWindow: (pageScope: string, from: number, to: number) => void,
  pageScope: string = scope,
): void {
  visibleRows[scope] = { from, to };
  setVisibleWindow(pageScope, from, to);
}

export function visibleRowsOf(scope: string): { from: number; to: number } | null {
  return visibleRows[scope] ?? null;
}

function clearVisibleRows(scope: string): void {
  delete visibleRows[scope];
  // Also drops the browse split's preview entry, as clearSearchState does.
  delete visibleRows[`${scope}::preview`];
}

registerTabRuntimeCleanup(clearVisibleRows);
