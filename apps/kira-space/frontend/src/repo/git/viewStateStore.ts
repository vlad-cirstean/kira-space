/**
 * `git-ui`'s `ViewStateStore` seam, backed by the pinned `repo-graph` tab's persisted state instead
 * of a webview's `getState`/`setState`. The graph view stays mounted across tab switches
 * (`keepMounted`), so this restores only on a cold mount (app restart, tab reopen), which would
 * otherwise re-walk the graph and lose scroll/selection. One instance per mount
 * (`RepoGraphView.vue`), scoped to that tab's id.
 *
 * The schema stays a permissive passthrough (`z.unknown()`): `git-ui`'s `parsePersistedViewState`
 * is the sole validator of the version-6 shape, on read here as on every other host.
 *
 * `parsePersistedViewState` is a constructor argument, not an import, so this file carries no
 * runtime import of `@kira/git-ui`, only a type-only one. `RepoGraphView.vue` already awaits
 * `loadGitUi()` before constructing this class; a static value import here would force the whole
 * `@kira/git-ui` chunk into `RepoGraphView.vue`'s eager module graph regardless of the dynamic
 * import (Vite's `INEFFECTIVE_DYNAMIC_IMPORT` warning).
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
