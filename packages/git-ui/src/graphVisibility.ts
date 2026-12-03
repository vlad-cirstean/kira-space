// A kept-mounted host (v-show) tells `CommitGrid.vue` it is backgrounded, so generation bumps defer
// the full rebuild until visible. Provided per mount in `main.ts`; absent means visible.
import { type InjectionKey, inject, type ShallowRef, shallowRef } from 'vue';

export const GRAPH_VISIBLE_KEY: InjectionKey<ShallowRef<boolean>> = Symbol('kira-graph-visible');

/** Always visible when nothing provides it. */
export function useGraphVisible(): ShallowRef<boolean> {
  return inject(GRAPH_VISIBLE_KEY, () => shallowRef(true), true);
}
