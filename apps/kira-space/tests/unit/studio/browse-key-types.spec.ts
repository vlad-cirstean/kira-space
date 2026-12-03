// ensureKeyTypes' own dedupe/supersede logic — interacting rules over an in-flight set plus a
// loadSeq guard, the "cache invalidation with interacting rules" case CLAUDE.md's own testing bar
// names.
import '@workbench/testing/unit/window';

import { describe, expect, test } from 'bun:test';
import { deferred } from '@workbench/testing/unit/async';
import { restoreAfterEach } from '@workbench/testing/unit/restoreAfterEach';
import { setActivePinia } from 'pinia';
import { pinia } from '../../../frontend/src/state/pinia';

setActivePinia(pinia);

const { control } = await import('../../../frontend/src/studio/bridge/control');
// createTabsStore's saveIfChanged serialises every save through one persistent chain.
(control as unknown as { tabsSave: typeof control.tabsSave }).tabsSave = () => Promise.resolve();
restoreAfterEach(control);
const { useTabsStore } = await import('../../../frontend/src/state/tabs');
const tabsStore = useTabsStore();
const { useBrowseViewStore } = await import('../../../frontend/src/studio/views/browse/state');
const browseViewStore = useBrowseViewStore();

async function flush(ticks = 10): Promise<void> {
  for (let i = 0; i < ticks; i++) await Promise.resolve();
}

async function openLoadedTab(connectionId: string, path: string): Promise<string> {
  const { id } = tabsStore.openBrowseTab(connectionId, path, { newTab: true });
  // biome-ignore lint/suspicious/noExplicitAny: a minimal fake, not the real TreeChildrenResult
  (control as any).treeChildren = async () => ({ nodes: [], truncated: false });
  await browseViewStore.load(id);
  return id;
}

describe('views/browse/state.ts — ensureKeyTypes dedupe/supersede (P63 §4.3)', () => {
  test('1. a path already known is not re-requested', async () => {
    const id = await openLoadedTab('conn-kt1', 'database:db0');
    let calls = 0;
    // biome-ignore lint/suspicious/noExplicitAny: a minimal fake, not the real bridge signature
    (control as any).treeKeyTypes = async (_cid: string, paths: string[]) => {
      calls++;
      return paths.map(() => 'string');
    };

    browseViewStore.ensureKeyTypes(id, ['database:db0/key:a']);
    await flush();
    expect(browseViewStore.runtime[id]?.keyTypes.get('database:db0/key:a')).toBe('string');
    expect(calls).toBe(1);

    browseViewStore.ensureKeyTypes(id, ['database:db0/key:a']);
    await Promise.resolve();
    expect(calls).toBe(1); // already known — no second call
  });

  test('2. a path already in flight is not requested twice', async () => {
    const id = await openLoadedTab('conn-kt2', 'database:db0');
    const calls: string[][] = [];
    const gate = deferred<string[]>();
    // biome-ignore lint/suspicious/noExplicitAny: a minimal fake, not the real bridge signature
    (control as any).treeKeyTypes = async (_cid: string, paths: string[]) => {
      calls.push(paths);
      return gate.promise;
    };

    browseViewStore.ensureKeyTypes(id, ['database:db0/key:a']);
    browseViewStore.ensureKeyTypes(id, ['database:db0/key:a']); // still in flight — must not start a second call

    expect(calls).toHaveLength(1);
    gate.resolve(['hash']);
    await flush();
    expect(browseViewStore.runtime[id]?.keyTypes.get('database:db0/key:a')).toBe('hash');
  });

  test('3. a response that lands after a level change is discarded', async () => {
    const id = await openLoadedTab('conn-kt3', 'database:db0');
    const gate = deferred<string[]>();
    // biome-ignore lint/suspicious/noExplicitAny: a minimal fake, not the real bridge signature
    (control as any).treeKeyTypes = async () => gate.promise;

    browseViewStore.ensureKeyTypes(id, ['database:db0/key:a']);

    // The level changes (and so loadSeq bumps) while the batch above is still in flight.
    // biome-ignore lint/suspicious/noExplicitAny: a minimal fake, not the real TreeChildrenResult
    (control as any).treeChildren = async () => ({ nodes: [], truncated: false });
    await browseViewStore.descend(id, 'database:db0/namespace:ns');

    gate.resolve(['string']);
    await flush();

    expect(browseViewStore.runtime[id]?.keyTypes.has('database:db0/key:a')).toBe(false);
  });

  test('4. a failed batch is silent and leaves rows re-fetchable', async () => {
    const id = await openLoadedTab('conn-kt4', 'database:db0');
    let calls = 0;
    // biome-ignore lint/suspicious/noExplicitAny: a minimal fake, not the real bridge signature
    (control as any).treeKeyTypes = async () => {
      calls++;
      throw new Error('E_QUERY: boom');
    };

    browseViewStore.ensureKeyTypes(id, ['database:db0/key:a']);
    await flush();
    expect(browseViewStore.runtime[id]?.keyTypes.has('database:db0/key:a')).toBe(false);
    expect(browseViewStore.runtime[id]?.status).not.toBe('error'); // a decorative badge never raises the load strip

    // biome-ignore lint/suspicious/noExplicitAny: a minimal fake, not the real bridge signature
    (control as any).treeKeyTypes = async (_cid: string, paths: string[]) => paths.map(() => 'set');
    browseViewStore.ensureKeyTypes(id, ['database:db0/key:a']); // the failed path is not stuck "pending" forever
    await flush();
    expect(browseViewStore.runtime[id]?.keyTypes.get('database:db0/key:a')).toBe('set');
    expect(calls).toBe(1);
  });
});
