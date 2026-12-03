import { SETTINGS } from '@kira/git-core';
import type { GitHostInfo, RepoSettingsPatch, RepoSettingsSnapshot } from '@kira/git-ipc';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { type ShallowRef, shallowRef } from 'vue';
import type { BridgeClient } from '../bridge/client.ts';

/** Sourced from the schema, not hand-copied: used before the first `repoSettings.get` resolves
 * and when no repo is open. */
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

/** One instance per component life, reset via `setRepoId` like `StashState`.
 * `repoSettings.changed` for another repository is ignored. */
export class RepoSettingsState {
  readonly settings: ShallowRef<RepoSettingsSnapshot>;
  /** Every registered git host provider; loaded once by `loadProviders`. */
  readonly providers: ShallowRef<readonly GitHostInfo[]> = shallowRef([]);

  readonly #bridge: BridgeClient;
  #repoId: string | undefined;
  readonly #unsubscribe: () => void;
  /** A bare counter shared by `reload()`, `set()` and the handler, not `createLatestRequest`,
   * which would cancel `set()`'s in-flight request. */
  #generation = 0;

  constructor(bridge: BridgeClient) {
    this.#bridge = bridge;
    this.settings = shallowRef(defaultRepoSettingsSnapshot());
    this.#unsubscribe = bridge.on('repoSettings.changed', (event) => {
      // A different repo's write must not overwrite this repo's values.
      if (event.repoId !== this.#repoId) return;
      this.#generation++;
      this.settings.value = event.settings;
    });
  }

  /** Called once per repo open/close; loads now, as a fresh repo emits no event. */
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
    // Claims this reload as the latest writer before awaiting.
    const generation = ++this.#generation;
    const settings = await this.#bridge.request('repoSettings.get', { repoId });
    // A repo switch or close mid-request must not let a stale response overwrite current state.
    if (this.#repoId !== repoId || generation !== this.#generation) return;
    this.settings.value = settings;
  }

  /** Always applies its result (the user is waiting), bumping `#generation` first so an
   * in-flight `reload()` cannot land on top. */
  async set(patch: RepoSettingsPatch): Promise<void> {
    const repoId = this.#repoId;
    if (repoId === undefined) return;
    const settings = await this.#bridge.request('repoSettings.set', { repoId, patch });
    if (this.#repoId !== repoId) return;
    this.#generation++;
    this.settings.value = settings;
  }

  /** A failed load can be retried. */
  async loadProviders(): Promise<void> {
    if (this.providers.value.length > 0) return;
    const { providers } = await this.#bridge.request('gitHost.providers', {});
    this.providers.value = providers;
  }

  dispose(): void {
    this.#unsubscribe();
  }
}
