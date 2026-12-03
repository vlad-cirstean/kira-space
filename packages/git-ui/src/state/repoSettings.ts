import { SETTINGS } from '@kira/git-core';
import type { GitHostInfo, RepoSettingsPatch, RepoSettingsSnapshot } from '@kira/git-ipc';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { type ShallowRef, shallowRef } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';

/** The schema's defaults, sourced not hand-copied (as App.vue's `FALLBACK_PAGE_SIZE`): used before
 *  the first `repoSettings.get` resolves and when no repo is open (`setRepoId(undefined)`). */
function defaultRepoSettingsSnapshot(): RepoSettingsSnapshot {
  return {
    'kiraSpace.graph.pageSize': SETTINGS['kiraSpace.graph.pageSize'].default,
    'kiraSpace.graph.scope': SETTINGS['kiraSpace.graph.scope'].default,
    'kiraSpace.stash.showInGraph': SETTINGS['kiraSpace.stash.showInGraph'].default,
    'kiraSpace.stash.includeUntracked': SETTINGS['kiraSpace.stash.includeUntracked'].default,
    'kiraSpace.review.baseCandidates': SETTINGS['kiraSpace.review.baseCandidates'].default,
    'kiraSpace.pull.strategy': SETTINGS['kiraSpace.pull.strategy'].default,
    'kiraSpace.gitHost.provider': SETTINGS['kiraSpace.gitHost.provider'].default,
    'kiraSpace.worktree.prepareScript': SETTINGS['kiraSpace.worktree.prepareScript'].default,
    'kiraSpace.worktree.basePath': SETTINGS['kiraSpace.worktree.basePath'].default,
    'kiraSpace.checkout.autoStash': SETTINGS['kiraSpace.checkout.autoStash'].default,
  };
}

/**
 * Per-repo display settings as reactive state: one instance per component life, reset via
 * `setRepoId`, like `StashState`.
 *
 * `repoSettings.changed` naming a different repository than the one tracked is ignored.
 */
export class RepoSettingsState {
  readonly settings: ShallowRef<RepoSettingsSnapshot>;
  /** Every registered git host provider, for the settings choice; loaded once by `loadProviders`. */
  readonly providers: ShallowRef<readonly GitHostInfo[]> = shallowRef([]);

  readonly #bridge: BridgeClient;
  #repoId: string | undefined;
  readonly #unsubscribe: () => void;
  /** One generation shared by `reload()`, `set()` and the event handler, bumped by whichever settles
   *  or arrives last, so a stale `reload()`/`set()` can never overwrite a fresher write or push.
   *  A bare counter, not `createLatestRequest`: that would cancel `set()`'s in-flight request when
   *  a `reload()` starts, and `set()`'s result must never be dropped (the user is waiting). */
  #generation = 0;

  constructor(bridge: BridgeClient) {
    this.#bridge = bridge;
    this.settings = shallowRef(defaultRepoSettingsSnapshot());
    this.#unsubscribe = bridge.on('repoSettings.changed', (event) => {
      // A different repo's own write — every field in event.settings belongs to a repository
      // that is not this one and must not overwrite this repo's own values.
      if (event.repoId !== this.#repoId) return;
      this.#generation++;
      this.settings.value = event.settings;
    });
  }

  /** Called once per repo open/close, like `RefsState.setRepoId`/`StashState.setRepoId`: loads the
   *  new repo's settings now, as a fresh repo emits no event. */
  setRepoId(repoId: string | undefined): void {
    this.#repoId = repoId;
    if (repoId === undefined) {
      this.settings.value = defaultRepoSettingsSnapshot();
      return;
    }
    fireAndForget(this.reload(), 'repoSettings');
  }

  async reload(): Promise<void> {
    const repoId = this.#repoId;
    if (repoId === undefined) return;
    // Claims this reload as the latest writer of `settings` (with `set()` and the
    // `repoSettings.changed` handler) before awaiting: a later reload, `set()` result or push bumps
    // `#generation`, marking this reply stale.
    const generation = ++this.#generation;
    const settings = await this.#bridge.request('repoSettings.get', { repoId });
    // A repo switch (or close) that lands while this request was in flight must not let a stale
    // response overwrite whatever is current now — StashState.reload's own guard, restated.
    if (this.#repoId !== repoId || generation !== this.#generation) return;
    this.settings.value = settings;
  }

  /** `RepoSettingsDialog.vue`'s save path: patches only the changed fields (`RepoSettingsPatch` is
   *  `.partial()`) and adopts the server's resulting snapshot rather than applying optimistically.
   *  Always applies its result (the user is waiting) but bumps `#generation` first, so an in-flight
   *  `reload()` cannot land on top of it. */
  async set(patch: RepoSettingsPatch): Promise<void> {
    const repoId = this.#repoId;
    if (repoId === undefined) return;
    const settings = await this.#bridge.request('repoSettings.set', { repoId, patch });
    if (this.#repoId !== repoId) return;
    this.#generation++;
    this.settings.value = settings;
  }

  /** Loads the provider list the first time it is asked for; a failed load can be retried. */
  async loadProviders(): Promise<void> {
    if (this.providers.value.length > 0) return;
    const { providers } = await this.#bridge.request('gitHost.providers', {});
    this.providers.value = providers;
  }

  dispose(): void {
    this.#unsubscribe();
  }
}
