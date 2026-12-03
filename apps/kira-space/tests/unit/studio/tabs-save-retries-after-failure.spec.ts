// saveIfChanged (state/tabs.ts) must not record lastSavedSnapshot before awaiting control.tabsSave.
import '@workbench/testing/unit/window';

import { describe, expect, spyOn, test } from 'bun:test';
import { restoreAfterEach } from '@workbench/testing/unit/restoreAfterEach';
import { setActivePinia } from 'pinia';
import { pinia } from '../../../frontend/src/state/pinia';
import { seedConnectionRecord } from './support/connectionRecord.ts';

setActivePinia(pinia);

const { control } = await import('../../../frontend/src/bridge/control');
restoreAfterEach(control);
const { useConnectionsStore } = await import('../../../frontend/src/studio/state/connections');
const connectionsStore = useConnectionsStore();
const { useTabsStore } = await import('../../../frontend/src/state/tabs');
const tabsStore = useTabsStore();

function flush(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

describe('state/tabs.ts saveIfChanged retries a snapshot a failed save never actually persisted', () => {
  test('a save that fails does not permanently block a later, identical-looking save', async () => {
    const logged = spyOn(console, 'error').mockImplementation(() => {});
    let calls = 0;
    let shouldFail = true;
    (control as unknown as { tabsSave: typeof control.tabsSave }).tabsSave = () => {
      calls += 1;
      return shouldFail ? Promise.reject(new Error('simulated FK failure')) : Promise.resolve();
    };

    seedConnectionRecord(connectionsStore, 'conn-tabs-1');
    const { id } = tabsStore.openStreamTab('conn-tabs-1', 'topic:orders', { newTab: true })!;
    await flush();
    expect(calls).toBe(1); // the open itself triggers saveNow -> saveIfChanged's first (failing) call

    shouldFail = false;
    tabsStore.activateTab(id);
    await flush();

    expect(calls).toBe(2);
    logged.mockRestore();
  });
});
