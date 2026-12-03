// Pending-request pattern for acting on a tab whose view may not be mounted or loaded yet (`editReferencedRow`).
// Imports nothing, so no cycle with menu.ts, state.ts or the host.

export interface CellFocusRequest {
  /** Page row index. Always 0 today (the filtered page holds the one record). */
  row: number;
  /** Which column to land on: the first column that is not part of the primary key, falling back
   *  to display column 0 when every column is. */
  prefer: 'first-non-key';
  /** Enter the grid's inline editor too, not just select. Self-gating (onBeforeEditCell) — this
   *  module introduces no editability rule of its own. */
  edit: boolean;
}

const hosts = new Map<string, (req: CellFocusRequest) => boolean>();
const pending = new Map<string, CellFocusRequest>();

/** SlickGridHost's own `onMounted`: registers this tab's `apply` (page/column resolve + focus). */
export function registerGridHost(tabId: string, apply: (req: CellFocusRequest) => boolean): void {
  hosts.set(tabId, apply);
}

/** SlickGridHost's own `onUnmounted` counterpart. */
export function unregisterGridHost(tabId: string): void {
  hosts.delete(tabId);
}

/** Applies `req` now when a host is registered for `tabId` and its `apply` succeeds; else stores it for the next
 *  `pageVersion` render (`consumeCellFocus`). */
export function requestCellFocus(tabId: string, req: CellFocusRequest): void {
  const apply = hosts.get(tabId);
  if (apply?.(req)) return;
  pending.set(tabId, req);
}

/** SlickGridHost's own `pageVersion` watch, after `grid.render()`: takes and clears `tabId`'s own
 *  pending request, if any. */
export function consumeCellFocus(tabId: string): CellFocusRequest | null {
  const req = pending.get(tabId) ?? null;
  if (req) pending.delete(tabId);
  return req;
}

/** Called by `state.ts`'s `load()` catch and tab-close cleanup: a load with no page cannot satisfy a request, and
 *  leaving it pending would let a later unrelated load consume it. */
export function clearCellFocus(tabId: string): void {
  pending.delete(tabId);
}
