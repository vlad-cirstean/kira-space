import type { CommitStore } from '@kira/git-core';
import { type ShallowRef, shallowRef } from 'vue';

/**
 * Selection by sha as well as row: a re-walk renumbers rows, so only `sha` survives a reset. `select(row)` resolves `sha` from `store`; `selectBySha` re-resolves after a reset. A sha not found (below the loaded range or gone from history) clears selection: selecting a different commit at the same row is the worst behaviour in a tool with destructive row actions. Takes `store` directly, not `GraphViewState`; `App.vue` wires the re-resolve.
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

  /** Re-resolves a selected sha against the store's current rows after a reset; returns whether found. A miss clears
   *  rather than leaving `row` on a stale sha. */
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
