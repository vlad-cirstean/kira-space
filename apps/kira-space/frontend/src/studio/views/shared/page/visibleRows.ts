import { registerTabRuntimeCleanup } from '@workbench/state/tabRuntime';

// A tab's visible page-row window, reported by the rendering view via reportVisibleWindow and read by runSearch as
// the scan's priority window (`opts.priority`). Distinct from the page module's setVisibleWindow, which prunes a
// decode cache keyed by page. A plain object: only read when a scan starts.
const visibleRows: Record<string, { from: number; to: number }> = {};

/** First and one-past-last page row of the rendered virtual items over `rowIndices`; null when
 *  nothing is rendered or an index is out of range. `rowIndices` is ascending but may be
 *  non-contiguous (filtering), so item indices are mapped through it. */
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
  // Widens the same way shared/page/search.ts's own clearSearchState does — see its comment.
  delete visibleRows[`${scope}::preview`];
}

registerTabRuntimeCleanup(clearVisibleRows);
