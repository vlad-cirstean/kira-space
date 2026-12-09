// ensureVariablesLoaded must dedupe and sequence.
import '@workbench/testing/unit/window';

import { describe, expect, test } from 'bun:test';
import type { ApiVariable } from '@shared/domain/variables';
import { deferred } from '@workbench/testing/unit/async';
import { restoreAfterEach } from '@workbench/testing/unit/restoreAfterEach';

const { control } = await import('../../../frontend/src/studio/bridge/control');
restoreAfterEach(control);
const { environmentVariablesKey: apiVariablesKey, loadVariableRows } = await import(
  '@workbench/environments/queries'
);
const { refreshQuery: refreshApiQuery } = await import('@workbench/state/queryClient');

function variable(overrides: Partial<ApiVariable>): ApiVariable {
  return {
    id: 'id',
    scope: 'collection',
    ownerId: 'col-1',
    name: 'token',
    value: 'value',
    isSecret: false,
    secretSet: false,
    sortOrder: 0,
    description: '',
    ...overrides,
  };
}

describe('loadVariableRows / refreshApiQuery race handling (P108 F2 successor)', () => {
  test('two concurrent loads for the same owner share one control.variablesList call', async () => {
    const collectionId = 'col-race-1';
    let calls = 0;
    const result = deferred<ApiVariable[]>();
    (control as unknown as { variablesList: typeof control.variablesList }).variablesList =
      async () => {
        calls++;
        return result.promise;
      };

    const first = loadVariableRows('collection', collectionId);
    const second = loadVariableRows('collection', collectionId);
    await Promise.resolve();
    expect(calls).toBe(1);

    result.resolve([variable({ id: 'v1', ownerId: collectionId, value: 'loaded' })]);
    expect(await first).toHaveLength(1);
    expect(await second).toHaveLength(1);
    expect(calls).toBe(1);
  });

  test('a stale in-flight fetch resolving after refreshApiQuery does not clobber the fresh reply', async () => {
    const collectionId = 'col-race-2';
    const slow = deferred<ApiVariable[]>();
    let call = 0;
    (control as unknown as { variablesList: typeof control.variablesList }).variablesList =
      async () => {
        call++;
        // The first call is slow and stale; refreshApiQuery's re-check once it settles gets the
        // fresh rows.
        return call === 1 ? slow.promise : [variable({ id: 'fresh', value: 'fresh-value' })];
      };

    const inFlight = loadVariableRows('collection', collectionId);
    await Promise.resolve();

    const refreshing = refreshApiQuery(apiVariablesKey('collection', collectionId));

    // The stale in-flight fetch's own reply lands after the change that triggered refreshApiQuery.
    slow.resolve([variable({ id: 'stale', value: 'stale-value' })]);
    await inFlight;
    await refreshing;

    // It still leaves the query invalidated, so the next read refetches instead of trusting the
    // stale reply.
    const after = await loadVariableRows('collection', collectionId);
    expect(after).toEqual([variable({ id: 'fresh', value: 'fresh-value' })]);
    expect(call).toBe(2);
  });
});
