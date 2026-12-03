import type { CommitStore } from '@kira/git-core';
import { type ShallowRef, shallowRef } from 'vue';

/** Selects by sha as well as row: a re-walk renumbers rows. A sha not found clears
 * selection: a different commit at the same row is dangerous with destructive row actions. */
export class SelectionState {
  readonly row: ShallowRef<number> = shallowRef(-1);
  readonly sha: ShallowRef<string | null> = shallowRef(null);

  readonly #store: CommitStore;

  constructor(store: CommitStore) {
    this.#store = store;
  }

  /** Out of range (including an empty store) clears instead of throwing: a stale row index
   * from before a reset is normal. */
  select(row: number): void {
    if (row < 0 || row >= this.#store.rowCount) {
      this.clear();
      return;
    }
    this.row.value = row;
    this.sha.value = this.#store.shaAt(row);
  }

  /** A miss clears rather than leaving `row` on a stale sha. */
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
