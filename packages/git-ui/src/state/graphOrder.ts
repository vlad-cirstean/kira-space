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

/** Branch-grouped row plan as reactive state. `rebuild` is the one place a `RowPlan` is built:
 * `App.vue` changes an input, then calls `GraphViewState.rebuildOrder()`. */
export class GraphOrderState {
  readonly plan: ShallowRef<RowPlan> = shallowRef(identityRowPlan(0));
  /** Bumped by every `rebuild()`/`reset()`: `GraphViewState`'s trigger to lay out again,
   * separate from `RowPlan.revision`. */
  readonly revision: ShallowRef<number> = shallowRef(0);

  #tips: readonly TipRef[] = [];
  /** `#tips` with each sha swapped for one `store` holds. */
  #applied: readonly TipRef[] = [];
  readonly #expandedKeys = new Set<string>();
  #collapseEnabled = false;

  /** Already in priority order; never reordered here. Does not trigger a rebuild. */
  setTips(tips: readonly TipRef[]): void {
    this.#tips = tips;
  }

  /** Maps a placeholder's `groupIndex` to `TipRef.label`; index `tips.length` is the synthetic
   * `other` group (branch-less wording). */
  get tips(): readonly TipRef[] {
    return this.#tips;
  }

  /** Toggles `key` (a `TipRef.key` or the `other` group's) in the session-only expanded set. */
  toggleGroup(key: string): void {
    if (this.#expandedKeys.has(key)) this.#expandedKeys.delete(key);
    else this.#expandedKeys.add(key);
  }

  /** Toolbar collapse-branches toggle: the live value `rebuild` reads; `App.vue` persists it. */
  setCollapseEnabled(on: boolean): void {
    this.#collapseEnabled = on;
  }

  /** `generation` is unread, taken so call sites name the store generation. */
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
    // Match against the tip list, not loaded rows: a re-walk rebuilds on a partial store, and an
    // unstreamed group keeps its expansion.
    if (this.#expandedKeys.size > 0) {
      const liveKeys = new Set<string>([OTHER_GROUP_KEY]);
      for (const tip of this.#tips) liveKeys.add(tip.key);
      for (const key of this.#expandedKeys) {
        if (!liveKeys.has(key)) this.#expandedKeys.delete(key);
      }
    }
  }

  /** A tip can name a commit `store` lacks (refs reload before the re-walk); keep the group's
   * last sha while the store holds it. */
  #effectiveTips(store: CommitStore): readonly TipRef[] {
    // An unborn branch has no object id; `rowOfSha` throws on a malformed one.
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

  /** Clears tips and expanded groups on repo switch; `collapseEnabled` is a standing preference
   * and survives. */
  reset(): void {
    this.#tips = [];
    this.#applied = [];
    this.#expandedKeys.clear();
    const revision = this.revision.value + 1;
    this.revision.value = revision;
    this.plan.value = identityRowPlan(0, revision);
  }
}
