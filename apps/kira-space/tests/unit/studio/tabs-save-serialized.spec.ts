import '@workbench/testing/unit/window';

import { describe, expect, test } from 'bun:test';
import { deferred } from '@workbench/testing/unit/async';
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

describe('state/tabs.ts saveIfChanged serialises and coalesces overlapping saves (F12)', () => {
  test('a save queued while another is in flight waits, and skips a since-superseded snapshot', async () => {
    const calls: unknown[][] = [];
    const gates: ReturnType<typeof deferred<void>>[] = [];
    (control as unknown as { tabsSave: typeof control.tabsSave }).tabsSave = (...args) => {
      calls.push(args);
      const gate = deferred<void>();
      gates.push(gate);
      return gate.promise;
    };

    seedConnectionRecord(connectionsStore, 'conn-tabs-2');
    const { id } = tabsStore.openStreamTab('conn-tabs-2', 'topic:orders', { newTab: true })!;
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(calls.length).toBe(1);

    tabsStore.activateTab(id);
    tabsStore.saveNow();
    expect(calls.length).toBe(1);

    tabsStore.closeTab(id);
    tabsStore.saveNow();
    expect(calls.length).toBe(1);

    gates[0]?.resolve();
    await new Promise((resolve) => setTimeout(resolve, 0));
    await new Promise((resolve) => setTimeout(resolve, 0));

    expect(calls.length).toBe(2);
    const s1Snapshot = JSON.stringify(calls[0]?.[0]);
    const s3Snapshot = JSON.stringify(calls[1]?.[0]);
    expect(s3Snapshot).not.toBe(s1Snapshot);

    gates[1]?.resolve();
    await new Promise((resolve) => setTimeout(resolve, 0));
    expect(calls.length).toBe(2);
  });
});
