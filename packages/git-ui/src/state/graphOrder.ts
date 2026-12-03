import {
  buildRowPlan,
  type CommitStore,
  identityRowPlan,
  OTHER_GROUP_KEY,
  type RowPlan,
  type TipRef,
} from '@kira/git-core';
import { type ShallowRef, shallowRef } from 'vue';

const FULL_SHA = /^(?:[0-9a-f]{40}|[0-9a-f]{64})$/;

/**
 * The branch-grouped row plan as reactive UI state: `GraphViewState`'s optional `order` (it falls
 * back to the identity plan). Owns exactly the inputs `buildRowPlan` needs and nothing computed from
 * them: the tip list (`App.vue` feeds it from `RefsState`/`StashState`; this class never imports
 * `RefsState`), the session-only expanded-group set (every repo open starts collapsed), and the
 * live `collapseEnabled` flag (`App.vue` persists it through `PersistedViewState`).
 *
 * `rebuild` is the one place a `RowPlan` is built, not run automatically by `setTips`/
 * `toggleGroup`/`setCollapseEnabled`, since it needs the `CommitStore` this class does not hold.
 * `App.vue` changes an input, then calls `GraphViewState.rebuildOrder()`, which calls `rebuild`
 * first. `revision` is a strictly-increasing counter a caller can diff to notice a rebuild landed.
 */
export class GraphOrderState {
  readonly plan: ShallowRef<RowPlan> = shallowRef(identityRowPlan(0));
  /** Bumped by every `rebuild()`/`reset()` call — `GraphViewState`'s own trigger for "the plan's
   *  inputs changed, lay it out again", kept separate from `RowPlan.revision` (which is only
   *  ever *read*, stamped at construction) so a watcher never has to reach into `plan.value`
   *  itself to know something moved. */
  readonly revision: ShallowRef<number> = shallowRef(0);

  #tips: readonly TipRef[] = [];
  /** The tips the last `rebuild` actually used: `#tips` with each sha swapped for one `store` holds. */
  #applied: readonly TipRef[] = [];
  readonly #expandedKeys = new Set<string>();
  #collapseEnabled = false;

  /** `App.vue`'s own watcher over `RefsState`/`StashState`, already in priority order —
   *  this class has no branch/stash/tag vocabulary of its own and never reorders what it is
   *  given. Does not itself trigger a rebuild; see this class's own doc comment. */
  setTips(tips: readonly TipRef[]): void {
    this.#tips = tips;
  }

  /** `columns.ts`'s `messageFormatter` reads this to turn a placeholder's `groupIndex` into the
   *  human label (`TipRef.label`) for its "N more commits on X" text; `RowPlan.groupKeyAt` exposes
   *  only the raw key. Index `tips.length` is the synthetic `other` group, with no `TipRef`:
   *  callers get `undefined` and fall back to branch-less wording. */
  get tips(): readonly TipRef[] {
    return this.#tips;
  }

  /** A collapsed group's own expand/collapse click — toggles `key` (a `TipRef.key`,
   *  or the synthetic `other` group's own key) in the session-only expanded set. */
  toggleGroup(key: string): void {
    if (this.#expandedKeys.has(key)) this.#expandedKeys.delete(key);
    else this.#expandedKeys.add(key);
  }

  /** The toolbar's collapse-branches toggle — the persisted half of this value
   *  lives in `App.vue`'s own `PersistedViewState`; this only holds the live value `rebuild`
   *  reads. */
  setCollapseEnabled(on: boolean): void {
    this.#collapseEnabled = on;
  }

  /** Builds a fresh `RowPlan` against `store`'s current rows and this class's inputs, and bumps
   *  `revision`: the one call that changes what `GraphViewState` lays out. `generation` is
   *  `GraphViewState.generation.value`; unread here, but taken so every call site is honest about
   *  which store generation the plan was built against. */
  rebuild(store: CommitStore, _generation: number): void {
    const revision = this.revision.value + 1;
    this.revision.value = revision;
    const tips = this.#effectiveTips(store);
    this.#applied = tips;
    const plan = buildRowPlan(store, tips, {
      expandedKeys: this.#expandedKeys,
      collapseEnabled: this.#collapseEnabled,
      revision,
    });
    this.plan.value = plan;
    // Prune keys naming no current tip. Matched against the tip list, never the loaded
    // rows: a restart-at-zero re-walk rebuilds on a partial store, and a group whose rows have not
    // streamed in yet must keep its expansion.
    if (this.#expandedKeys.size > 0) {
      const liveKeys = new Set<string>([OTHER_GROUP_KEY]);
      for (const tip of this.#tips) liveKeys.add(tip.key);
      for (const key of this.#expandedKeys) {
        if (!liveKeys.has(key)) this.#expandedKeys.delete(key);
      }
    }
  }

  /** Refs reload before the graph re-walks, so a requested tip can name a commit `store` lacks.
   *  Such a tip would own no rows and collapse the rows it should keep: HEAD's group empties and
   *  every other row falls into a contracted group. Keep the sha the group last used while the
   *  store still holds it. */
  #effectiveTips(store: CommitStore): readonly TipRef[] {
    // A ref can carry no object id (unborn branch); `rowOfSha` throws on a malformed one.
    const holds = (sha: string) => FULL_SHA.test(sha) && store.rowOfSha(sha) >= 0;
    const appliedByKey = new Map(this.#applied.map((tip) => [tip.key, tip]));
    const previousHead = this.#applied[0];
    return this.#tips.map((tip, index) => {
      if (holds(tip.sha)) return tip;
      if (index === 0 && previousHead !== undefined && holds(previousHead.sha)) {
        return { ...tip, sha: previousHead.sha };
      }
      const sameKey = appliedByKey.get(tip.key);
      if (sameKey !== undefined && holds(sameKey.sha)) {
        return { ...tip, sha: sameKey.sha };
      }
      return tip;
    });
  }

  /** Called alongside `GraphViewState.reset()` on a repo switch: clears the tip list and every
   *  expanded group (per-repo session data); `collapseEnabled` is a standing preference and
   *  survives. Sets `plan` to an empty identity plan directly, since a repo switch has no store to
   *  build one against yet. */
  reset(): void {
    this.#tips = [];
    this.#applied = [];
    this.#expandedKeys.clear();
    const revision = this.revision.value + 1;
    this.revision.value = revision;
    this.plan.value = identityRowPlan(0, revision);
  }
}
