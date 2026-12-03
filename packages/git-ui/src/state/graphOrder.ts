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
 * Branch-grouped row plan as reactive UI state: `GraphViewState`'s optional `order` (falls back to the identity plan). Owns only `buildRowPlan`'s inputs: the tip list (`App.vue` feeds it from `RefsState`/`StashState`), the session-only expanded-group set (every repo open starts collapsed) and the live `collapseEnabled` flag (persisted by `App.vue`).
 *
 * `rebuild` is the one place a `RowPlan` is built; setters do not call it, since it needs the `CommitStore`. `App.vue` changes an input, then calls `GraphViewState.rebuildOrder()`. `revision` is a strictly-increasing counter to detect a rebuild.
 */
export class GraphOrderState {
  readonly plan: ShallowRef<RowPlan> = shallowRef(identityRowPlan(0));
  /** Bumped by every `rebuild()`/`reset()`: `GraphViewState`'s trigger to lay out again. Separate from
   *  `RowPlan.revision` (stamped at construction) so a watcher need not reach into `plan.value`. */
  readonly revision: ShallowRef<number> = shallowRef(0);

  #tips: readonly TipRef[] = [];
  /** The tips the last `rebuild` actually used: `#tips` with each sha swapped for one `store` holds. */
  #applied: readonly TipRef[] = [];
  readonly #expandedKeys = new Set<string>();
  #collapseEnabled = false;

  /** Tips from `App.vue`'s watcher, already in priority order; never reordered here. Does not trigger a rebuild. */
  setTips(tips: readonly TipRef[]): void {
    this.#tips = tips;
  }

  /** `columns.ts`'s `messageFormatter` maps a placeholder's `groupIndex` to `TipRef.label` for "N more commits on X";
   *  `RowPlan.groupKeyAt` has only the raw key. Index `tips.length` is the synthetic `other` group (no `TipRef`):
   *  callers fall back to branch-less wording. */
  get tips(): readonly TipRef[] {
    return this.#tips;
  }

  /** A collapsed group's own expand/collapse click — toggles `key` (a `TipRef.key`,
   *  or the synthetic `other` group's own key) in the session-only expanded set. */
  toggleGroup(key: string): void {
    if (this.#expandedKeys.has(key)) this.#expandedKeys.delete(key);
    else this.#expandedKeys.add(key);
  }

  /** Toolbar collapse-branches toggle: the live value `rebuild` reads; `App.vue` persists it. */
  setCollapseEnabled(on: boolean): void {
    this.#collapseEnabled = on;
  }

  /** Builds a fresh `RowPlan` from `store`'s rows and this class's inputs and bumps `revision`. `generation`
   *  (`GraphViewState.generation.value`) is unread, taken so call sites name the store generation. */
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
    // Prune keys naming no current tip, matched against the tip list, not loaded rows: a restart-at-zero re-walk
    // rebuilds on a partial store, and an unstreamed group must keep its expansion.
    if (this.#expandedKeys.size > 0) {
      const liveKeys = new Set<string>([OTHER_GROUP_KEY]);
      for (const tip of this.#tips) liveKeys.add(tip.key);
      for (const key of this.#expandedKeys) {
        if (!liveKeys.has(key)) this.#expandedKeys.delete(key);
      }
    }
  }

  /** Refs reload before the graph re-walks, so a requested tip can name a commit `store` lacks; it would own no rows
   *  and collapse the rows it should keep. Keep the sha the group last used while the store still holds it. */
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

  /** Called with `GraphViewState.reset()` on repo switch: clears tips and expanded groups; `collapseEnabled` is a
   *  standing preference and survives. Sets an empty identity plan directly (no store yet). */
  reset(): void {
    this.#tips = [];
    this.#applied = [];
    this.#expandedKeys.clear();
    const revision = this.revision.value + 1;
    this.revision.value = revision;
    this.plan.value = identityRowPlan(0, revision);
  }
}
