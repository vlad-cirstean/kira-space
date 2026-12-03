// Two properties of project/state/tree.ts.
// 1. `children` (the node cache) is its own shallowReactive: writers replace or delete whole rowKey entries, never a node's field, so deep reactive() would Proxy thousands of nodes for nothing (tests 1-2); `expanded`/`loading` are Sets mutated in place, tracked only under deep reactivity, so treeState stays reactive() (test 3).
// 2. searchResult recomputes over every cached node and SearchBox.vue writes treeState.search per keystroke: a burst of synchronous writes must settle into one update (test 4).
import '@workbench/testing/unit/window';

import { describe, expect, test } from 'bun:test';
import { sleep } from '@workbench/testing/unit/async';
import { setActivePinia } from 'pinia';
import { effect, isShallow } from 'vue';
import { pinia } from '../../../frontend/src/state/pinia';

setActivePinia(pinia);

const { useTreeStore } = await import('../../../frontend/src/studio/project/state/tree');
const treeStore = useTreeStore();

describe('tree state reactivity (P2 R1)', () => {
  test('1. treeStore.children is a shallow-reactive cache, not a deep one', () => {
    expect(isShallow(treeStore.children)).toBe(true);
  });

  test('2. replacing or deleting a whole children[key] entry is still tracked', () => {
    const key = 'conn-shallow-1|';
    let seen: unknown;
    effect(() => {
      seen = treeStore.children[key];
    });
    expect(seen).toBeUndefined();

    treeStore.children[key] = [];
    expect(seen).toEqual([]);

    delete treeStore.children[key];
    expect(seen).toBeUndefined();
  });

  test('3. expanded/loading Sets stay deep-reactive: in-place add()/delete() is tracked', () => {
    const key = 'conn-shallow-2|';
    let expandedSeen = false;
    effect(() => {
      expandedSeen = treeStore.expanded.has(key);
    });
    expect(expandedSeen).toBe(false);

    treeStore.expanded.add(key);
    expect(expandedSeen).toBe(true);

    treeStore.expanded.delete(key);
    expect(expandedSeen).toBe(false);
  });

  test('4. rapid search keystrokes only settle the active query once, after typing pauses', async () => {
    treeStore.search = '';
    await sleep(250);
    expect(treeStore.activeSearchQuery).toBe('');

    for (const partial of ['o', 'or', 'ord', 'orde', 'order']) {
      treeStore.search = partial;
    }
    // Still the pre-burst query immediately after the synchronous writes — the debounce hasn't
    // fired yet, so a full tree recompute hasn't run for any of the five keystrokes.
    expect(treeStore.activeSearchQuery).toBe('');

    await sleep(50);
    expect(treeStore.activeSearchQuery).toBe('');

    await sleep(250);
    expect(treeStore.activeSearchQuery).toBe('order');
  });
});
