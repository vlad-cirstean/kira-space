import type { CommitStore } from '@kira/git-core';
import { type ShallowRef, shallowRef } from 'vue';

/** Selects by sha as well as row: a re-walk renumbers rows. An unfound sha clears selection, never
 * lands on another commit. */
export class SelectionState {
  readonly row: ShallowRef<number> = shallowRef(-1);
  readonly sha: ShallowRef<string | null> = shallowRef(null);

  readonly #store: CommitStore;

  constructor(store: CommitStore) {
    this.#store = store;
  }

  /** Out of range (empty store too) clears instead of throwing: a stale row index after a reset is
   * normal. */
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
