/**
 * `git-ui`'s `ViewStateStore` backed by the pinned `repo-graph` tab's persisted state; restores on
 * cold mount only. Value-importing `parsePersistedViewState` would defeat the dynamic import.
 */
import type { PersistedViewState, ViewStateStore } from '@kira/git-ui';
import { asRepoGraphTab } from '../../state/tabDomain';
import { useTabsStore } from '../../state/tabs';

export class TabViewStateStore implements ViewStateStore {
  readonly #tabId: string;
  readonly #parse: (raw: unknown) => PersistedViewState | null;

  constructor(tabId: string, parse: (raw: unknown) => PersistedViewState | null) {
    this.#tabId = tabId;
    this.#parse = parse;
  }

  read(): PersistedViewState | null {
    const tab = asRepoGraphTab(useTabsStore().tabs.find((t) => t.id === this.#tabId));
    if (!tab) return null;
    return this.#parse(tab.state.viewState);
  }

  write(state: PersistedViewState): void {
    useTabsStore().patchRepoGraphTabState(this.#tabId, { viewState: state });
  }
}
