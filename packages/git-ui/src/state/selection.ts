import type { CommitStore } from '@kira/git-core';
import { type ShallowRef, shallowRef } from 'vue';

/**
 * Selection state, stored by sha as well as row: refresh must preserve selection and a re-walk
 * renumbers every row, so `row` is a position in the current layout and only `sha` survives a reset.
 *
 * `select(row)` is what a click/keyboard-nav handler calls, resolving `sha` from `store`.
 * `selectBySha(sha)` is the re-resolution path after a reset (once the store holds rows again): it
 * moves `row` to wherever the sha now lives. When the sha is not found (below the loaded range, or
 * gone from history), selection clears outright: selecting a different commit at the same row would
 * be the worst behaviour in a tool with destructive actions on the selected row.
 *
 * Takes `store` directly, not a `GraphViewState`: it only reads row/sha lookups, neither state class
 * references the other, and `App.vue` wires "store reset, re-resolve the previous selection".
 */
export class SelectionState {
  readonly row: ShallowRef<number> = shallowRef(-1);
  readonly sha: ShallowRef<string | null> = shallowRef(null);

  readonly #store: CommitStore;

  constructor(store: CommitStore) {
    this.#store = store;
  }

  /** Selects a loaded row by index. Out of range (including an empty store) clears instead of
   *  throwing — a stale row index from before a reset is a normal input here, not a bug. */
  select(row: number): void {
    if (row < 0 || row >= this.#store.rowCount) {
      this.clear();
      return;
    }
    this.row.value = row;
    this.sha.value = this.#store.shaAt(row);
  }

  /** Re-resolves a previously selected sha against the store's *current* rows — the path a
   *  reset's aftermath uses. Returns whether it found the commit; on a miss it clears rather
   *  than leaving `row` pointing at row `-1`'s old, no-longer-meaningful sha. */
  selectBySha(sha: string): boolean {
    const row = this.#store.rowOfSha(sha);
    if (row === -1) {
      this.clear();
      return false;
    }
    this.row.value = row;
    this.sha.value = sha;
    return true;
  }

  clear(): void {
    this.row.value = -1;
    this.sha.value = null;
  }
}
