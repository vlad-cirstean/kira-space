import '@workbench/testing/unit/window';

import { afterAll, describe, expect, test } from 'bun:test';
import type { CollectionItemSummary, CollectionSummary } from '@shared/domain/collections';
import type { Environment } from '@shared/domain/environments';
import type { ApiVariable } from '@shared/domain/variables';
import { queryClient, refreshQuery } from '@workbench/state/queryClient';
import { restoreAfterEach } from '@workbench/testing/unit/restoreAfterEach';
import { setActivePinia } from 'pinia';
import { computed } from 'vue';
import { pinia } from '../../../frontend/src/state/pinia';
import { benignTabsSave } from './support/benignTabsSave.ts';

setActivePinia(pinia);

const { control } = await import('../../../frontend/src/studio/bridge/control');
// The originals are captured here and restored in afterAll, so bridge-unwrap.spec.ts's check never
// sees this file's stubs.
const originalVariablesListEnvironments = control.variablesListEnvironments;
const originalCollectionsList = control.collectionsList;
const originalTabsSave = control.tabsSave;
afterAll(() => {
  control.tabsSave = originalTabsSave;
  control.variablesListEnvironments = originalVariablesListEnvironments;
  control.collectionsList = originalCollectionsList;
});
(
  control as unknown as { variablesListEnvironments: typeof control.variablesListEnvironments }
).variablesListEnvironments = async () => [];
(control as unknown as { collectionsList: typeof control.collectionsList }).collectionsList =
  async () => ({ collections: [], items: [] });
// Closing tabs on delete triggers tabsSave; unmocked it wedges the shared tabs store's saveChain
// for later specs.
(control as unknown as { tabsSave: typeof control.tabsSave }).tabsSave = () => Promise.resolve();
restoreAfterEach(control);
await benignTabsSave();
const { provideEnvironments } = await import('../../../frontend/src/environments/seam');
const { useEnvironmentsStore } = await import('@workbench/environments/store');
const {
  environmentVariablesKey: apiVariablesKey,
  environmentsKey: apiEnvironmentsKey,
  loadVariableRows,
  reconcileEnvironments,
} = await import('@workbench/environments/queries');
const { apiCollectionsTreeKey, reconcileTree } = await import(
  '../../../frontend/src/studio/api/state/apiQueries'
);
const { useTabIncognitoStore } = await import('../../../frontend/src/studio/state/tabIncognito');
const { useCollectionsStore } = await import('../../../frontend/src/studio/api/state/collections');

provideEnvironments();
const environmentsStore = useEnvironmentsStore();
useCollectionsStore();
// Lets both stores' initial fetch settle before any test runs.
await new Promise((resolve) => setTimeout(resolve, 0));

function environment(id: string): Environment {
  return {
    id,
    name: id,
    file: `${id}.yaml`,
    description: '',
    color: 'none',
    sortOrder: 0,
    isActive: false,
  };
}

function collection(id: string, name: string): CollectionSummary {
  return {
    id,
    name,
    file: `${id}.yaml`,
    environment: 'active',
    sortOrder: 0,
    createdAt: '',
    updatedAt: '',
  };
}

function folder(id: string, collectionId: string): CollectionItemSummary {
  return {
    id,
    collectionId,
    parentId: null,
    kind: 'folder',
    name: id,
    sortOrder: 0,
    method: '',
    url: '',
    protocol: 'http',
    createdAt: '',
    updatedAt: '',
  };
}

function variable(id: string, ownerId: string): ApiVariable {
  return {
    id,
    scope: 'environment',
    ownerId,
    name: 'token',
    value: 'value',
    isSecret: false,
    secretSet: false,
    sortOrder: 0,
    description: '',
  };
}

/**
 * notifyManager batches with setTimeout(0), so readers lag a refetch by one macrotask; wait that
 * tick out.
 */
function flush(): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, 0));
}

describe('a removed environment evicts the incognito override and the cached variables query', () => {
  test('an incognito tab pointing at the removed environment falls back to the app-wide selection', async () => {
    const tabId = 'tab-incognito-1';
    const envId = 'env-to-delete-1';
    queryClient.setQueryData(apiEnvironmentsKey, [environment(envId)]);
    await flush();
    useTabIncognitoStore().setIncognito(tabId, true);
    environmentsStore.setOverride(tabId, envId);
    expect(environmentsStore.environmentIdFor('active', tabId)).toBe(envId);

    (
      control as unknown as { variablesListEnvironments: typeof control.variablesListEnvironments }
    ).variablesListEnvironments = async () => [];

    await refreshQuery(apiEnvironmentsKey);
    reconcileEnvironments();
    await flush();

    expect(environmentsStore.environmentIdFor('active', tabId)).toBe('');
  });

  test('an incognito Off pick survives a list change and a pick moves readers of the override', async () => {
    const tabId = 'tab-incognito-off';
    const envId = 'env-kept-1';
    queryClient.setQueryData(apiEnvironmentsKey, [environment(envId)]);
    await flush();
    useTabIncognitoStore().setIncognito(tabId, true);
    const read = computed(() => environmentsStore.environmentIdFor('active', tabId));
    expect(read.value).toBe('');
    environmentsStore.setOverride(tabId, envId);
    expect(read.value).toBe(envId);
    environmentsStore.setOverride(tabId, '');
    expect(read.value).toBe('');
    expect(environmentsStore.overrideFor(tabId)).toBe('');

    queryClient.setQueryData(apiEnvironmentsKey, [environment(envId), environment('env-kept-2')]);
    await flush();

    expect(environmentsStore.overrideFor(tabId)).toBe('');
  });

  test('a removed environment evicts its cached variables query, not just the environments list', async () => {
    const envId = 'env-to-delete-2';
    (control as unknown as { variablesList: typeof control.variablesList }).variablesList =
      async () => [variable('v1', envId)];
    await loadVariableRows('environment', envId);
    expect(queryClient.getQueryData(apiVariablesKey('environment', envId))).toHaveLength(1);

    (
      control as unknown as { variablesListEnvironments: typeof control.variablesListEnvironments }
    ).variablesListEnvironments = async () => [];

    await refreshQuery(apiEnvironmentsKey);
    reconcileEnvironments();

    // reconcileEnvironments reads the query cache directly (an imperative reader) —
    // no reactivity lag to wait out here.
    expect(queryClient.getQueryData(apiVariablesKey('environment', envId))).toBeUndefined();
    expect(queryClient.getQueryData<Environment[]>(apiEnvironmentsKey)).toEqual([]);

    // A later loadVariableRows for the evicted id must re-fetch, not return a stale cache entry.
    let calls = 0;
    (control as unknown as { variablesList: typeof control.variablesList }).variablesList =
      async () => {
        calls++;
        return [variable('v2', envId)];
      };
    const rows = await loadVariableRows('environment', envId);
    expect(calls).toBe(1);
    expect(rows).toHaveLength(1);
  });
});

describe('a removed collection evicts the collection-scope variables query (reconcileTree)', () => {
  test('a removed collection evicts its cached variables query, not just the tree', async () => {
    const collectionId = 'col-to-delete-1';
    queryClient.setQueryData(apiCollectionsTreeKey, {
      collections: [collection(collectionId, 'Orders API')],
      items: [folder('folder-1', collectionId)],
    });

    (control as unknown as { variablesList: typeof control.variablesList }).variablesList =
      async () => [variable('v1', collectionId)];
    await loadVariableRows('collection', collectionId);
    expect(queryClient.getQueryData(apiVariablesKey('collection', collectionId))).toHaveLength(1);

    (control as unknown as { collectionsList: typeof control.collectionsList }).collectionsList =
      async () => ({ collections: [], items: [] });

    await refreshQuery(apiCollectionsTreeKey);
    reconcileTree();

    // reconcileTree reads the query cache directly (an imperative reader) — no reactivity
    // lag to wait out here.
    expect(queryClient.getQueryData(apiVariablesKey('collection', collectionId))).toBeUndefined();
    expect(
      queryClient.getQueryData<{ collections: CollectionSummary[] }>(apiCollectionsTreeKey)
        ?.collections,
    ).toEqual([]);
  });
});
