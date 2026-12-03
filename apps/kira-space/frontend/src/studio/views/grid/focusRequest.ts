// Pending-request pattern for acting on a tab whose view may not be mounted or loaded yet. Imports
// nothing, avoiding cycles.

export interface CellFocusRequest {
  /** Page row index; always 0 today (the filtered page holds one record). */
  row: number;
  /** First column outside the primary key, else display column 0. */
  prefer: 'first-non-key';
  /** Enter the inline editor too, not just select; self-gating via onBeforeEditCell. */
  edit: boolean;
}

const hosts = new Map<string, (req: CellFocusRequest) => boolean>();
const pending = new Map<string, CellFocusRequest>();

export function registerGridHost(tabId: string, apply: (req: CellFocusRequest) => boolean): void {
  hosts.set(tabId, apply);
}

export function unregisterGridHost(tabId: string): void {
  hosts.delete(tabId);
}

/**
 * Applies `req` now when a host is registered for `tabId` and `apply` succeeds; else stores it for
 * the next `pageVersion` render.
 */
export function requestCellFocus(tabId: string, req: CellFocusRequest): void {
  const apply = hosts.get(tabId);
  if (apply?.(req)) return;
  pending.set(tabId, req);
}

export function consumeCellFocus(tabId: string): CellFocusRequest | null {
  const req = pending.get(tabId) ?? null;
  if (req) pending.delete(tabId);
  return req;
}

/**
 * Called by `load()` catch and tab-close cleanup: a page-less load cannot satisfy a request, and a
 * pending one would leak into a later load.
 */
export function clearCellFocus(tabId: string): void {
  pending.delete(tabId);
}
