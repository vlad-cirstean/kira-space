// A kept-mounted host (v-show) tells `CommitGrid.vue` it is backgrounded, deferring rebuilds until
// visible; absent means visible.
import { type InjectionKey, inject, type ShallowRef, shallowRef } from 'vue';

export const GRAPH_VISIBLE_KEY: InjectionKey<ShallowRef<boolean>> = Symbol('kira-graph-visible');

/** Always visible when nothing provides it. */
export function useGraphVisible(): ShallowRef<boolean> {
  return inject(GRAPH_VISIBLE_KEY, () => shallowRef(true), true);
}
