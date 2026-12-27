import { TIMING } from './timing';

export interface NavRow {
  key: string;
  disabled?: boolean;
  depth?: number;
  hasChildren?: boolean;
  expanded?: boolean;
}

export type NavAction =
  | { kind: 'move'; index: number }
  | { kind: 'expand'; index: number }
  | { kind: 'collapse'; index: number }
  | { kind: 'none' };

const NONE: NavAction = { kind: 'none' };

function firstEnabled(rows: readonly NavRow[], from: number, step: 1 | -1): number {
  for (let i = from; i >= 0 && i < rows.length; i += step) {
    if (!rows[i].disabled) return i;
  }
  return -1;
}

function treeRight(rows: readonly NavRow[], active: number): NavAction {
  const row = rows[active];
  if (row.hasChildren && !row.expanded) return { kind: 'expand', index: active };
  const next = rows[active + 1];
  if (row.expanded && next && !next.disabled && (next.depth ?? 0) > (row.depth ?? 0)) {
    return { kind: 'move', index: active + 1 };
  }
  return NONE;
}

function treeLeft(rows: readonly NavRow[], active: number): NavAction {
  const row = rows[active];
  if (row.expanded && row.hasChildren) return { kind: 'collapse', index: active };
  for (let i = active - 1; i >= 0; i--) {
    if ((rows[i].depth ?? 0) < (row.depth ?? 0)) {
      return rows[i].disabled ? NONE : { kind: 'move', index: i };
    }
  }
  return NONE;
}

/** WAI-ARIA tree keys; Up/Down skip disabled rows without wrapping. `active` is -1 when no row
 * holds the roving stop. */
export function navigate(
  rows: readonly NavRow[],
  active: number,
  key: string,
  tree: boolean,
): NavAction {
  const move = (index: number): NavAction =>
    index >= 0 && index !== active ? { kind: 'move', index } : NONE;
  if (key === 'ArrowDown') return move(firstEnabled(rows, active < 0 ? 0 : active + 1, 1));
  if (key === 'ArrowUp') {
    return move(active < 0 ? firstEnabled(rows, 0, 1) : firstEnabled(rows, active - 1, -1));
  }
  if (key === 'Home') return move(firstEnabled(rows, 0, 1));
  if (key === 'End') return move(firstEnabled(rows, rows.length - 1, -1));
  if (!tree || active < 0) return NONE;
  if (key === 'ArrowRight') return treeRight(rows, active);
  if (key === 'ArrowLeft') return treeLeft(rows, active);
  return NONE;
}

/** One repeated character cycles rows starting with it; a longer buffer prefix-matches from the
 * active row. Resets after `timeout` ms. */
export function createTypeahead(now: () => number = Date.now, timeout: number = TIMING.typeahead) {
  let buffer = '';
  let last = Number.NEGATIVE_INFINITY;
  return {
    press(char: string, rows: readonly (string | null)[], active: number): number {
      const t = now();
      buffer = t - last > timeout ? char : buffer + char;
      last = t;
      const needle = buffer.toLowerCase();
      const cycling = [...needle].every((c) => c === needle[0]);
      const search = cycling ? needle[0] : needle;
      const start = cycling ? active + 1 : Math.max(active, 0);
      for (let n = 0; n < rows.length; n++) {
        const i = (start + n) % rows.length;
        const text = rows[i];
        if (text?.toLowerCase().startsWith(search)) return i;
      }
      return -1;
    },
    reset(): void {
      buffer = '';
      last = Number.NEGATIVE_INFINITY;
    },
  };
}

/** A request may land before its row renders (virtual list scrolls first); `flush` retries after
 * each render. A newer request replaces it. */
export function createPendingFocus(attempt: (key: string) => boolean) {
  let pending: string | null = null;
  return {
    request(key: string): void {
      pending = key;
      this.flush();
    },
    flush(): void {
      if (pending !== null && attempt(pending)) pending = null;
    },
    get pending(): string | null {
      return pending;
    },
  };
}
