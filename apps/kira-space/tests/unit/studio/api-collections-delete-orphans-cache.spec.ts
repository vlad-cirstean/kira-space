// A folder or a collection leaves the tree (its file was edited or removed, in this window or
// another) and every descendant request leaves with it.
import '@workbench/testing/unit/window';

import { afterAll, describe, expect, test } from 'bun:test';
import type { CollectionItemSummary, CollectionSummary } from '@shared/domain/collections';
import { queryClient } from '@workbench/state/queryClient';
import { restoreAfterEach } from '@workbench/testing/unit/restoreAfterEach';
import { setActivePinia } from 'pinia';
import { pinia } from '../../../frontend/src/state/pinia';
import {
  apiCollectionsTreeKey,
  apiSavedRequestKey,
  loadSavedRequest,
  reconcileTree,
  refreshApiQuery,
} from '../../../frontend/src/studio/api/state/apiQueries';

setActivePinia(pinia);

const { control } = await import('../../../frontend/src/studio/bridge/control');
// The original is captured here and restored in afterAll, so bridge-unwrap.spec.ts's "every control
// method rejects" check never sees this file's default.
const originalCollectionsList = control.collectionsList;
afterAll(() => {
  control.collectionsList = originalCollectionsList;
});
(control as unknown as { collectionsList: typeof control.collectionsList }).collectionsList =
  async () => ({ collections: [], items: [] });
restoreAfterEach(control);
const { useCollectionsStore } = await import('../../../frontend/src/studio/api/state/collections');

const collectionsStore = useCollectionsStore();
// Lets the store's eager initial fetch settle so refreshApiQuery's in-flight capture does not mistake it for a test fetch.
await new Promise((resolve) => setTimeout(resolve, 0));

// Collections/items are a computed view over the TanStack Query cache; seed it as a List response would.
function seedTree(collections: CollectionSummary[], items: CollectionItemSummary[]): void {
  queryClient.setQueryData(apiCollectionsTreeKey, { collections, items });
}

function savedRequestCache(itemId: string): unknown {
  return queryClient.getQueryData(apiSavedRequestKey(itemId));
}

function collection(id: string, name: string): CollectionSummary {
  return { id, name, file: `${id}.yaml`, sortOrder: 0, createdAt: '', updatedAt: '' };
}

function folder(
  id: string,
  collectionId: string,
  parentId: string | null,
  name: string,
): CollectionItemSummary {
  return {
    id,
    collectionId,
    parentId,
    kind: 'folder',
    name,
    sortOrder: 0,
    method: '',
    url: '',
    protocol: 'http',
    createdAt: '',
    updatedAt: '',
  };
}

function request(
  id: string,
  collectionId: string,
  parentId: string | null,
  name: string,
): CollectionItemSummary {
  return {
    id,
    collectionId,
    parentId,
    kind: 'request',
    name,
    sortOrder: 0,
    method: 'GET',
    url: `https://api.example.com/${name}`,
    protocol: 'http',
    createdAt: '',
    updatedAt: '',
  };
}

// Only fields httpSavedRequestSchema requires without a default matter; loadSavedRequest's parse fills the rest.
function savedRequest(name: string): Awaited<ReturnType<typeof control.collectionsGetRequest>> {
  return { method: 'GET', url: `https://api.example.com/${name}` } as Awaited<
    ReturnType<typeof control.collectionsGetRequest>
  >;
}

describe('a tree refresh purges the whole removed subtree from the request caches', () => {
  test('a removed folder also drops its nested requests, not just the folder itself', async () => {
    // col-1
    //   folder-1 ("Auth")
    //     req-1 ("Login")           <- direct child
    //     folder-2 ("Nested")
    //       req-2 ("Refresh token") <- grandchild, via a nested folder
    //   req-3 ("Health check")      <- sibling, must survive
    seedTree(
      [collection('col-1', 'Orders API')],
      [
        folder('folder-1', 'col-1', null, 'Auth'),
        request('req-1', 'col-1', 'folder-1', 'Login'),
        folder('folder-2', 'col-1', 'folder-1', 'Nested'),
        request('req-2', 'col-1', 'folder-2', 'Refresh token'),
        request('req-3', 'col-1', null, 'Health check'),
      ],
    );

    (
      control as unknown as { collectionsGetRequest: typeof control.collectionsGetRequest }
    ).collectionsGetRequest = async (id: string) => savedRequest(id);
    await loadSavedRequest('req-1');
    await loadSavedRequest('req-2');
    await loadSavedRequest('req-3');
    expect(savedRequestCache('req-1')).not.toBeNull();
    expect(savedRequestCache('req-2')).not.toBeNull();
    expect(savedRequestCache('req-3')).not.toBeNull();

    (control as unknown as { collectionsList: typeof control.collectionsList }).collectionsList =
      async () => ({
        collections: collectionsStore.collections,
        // Mirrors the real cascade: folder-1, req-1, folder-2 and req-2 are all gone post-removal.
        items: collectionsStore.items.filter((item) => item.id === 'req-3'),
      });

    await refreshApiQuery(apiCollectionsTreeKey);
    reconcileTree();

    expect(savedRequestCache('req-1')).toBeNull();
    expect(savedRequestCache('req-2')).toBeNull();
    expect(savedRequestCache('req-3')).not.toBeNull();
  });

  test('a removed collection purges every item in it, regardless of nesting depth', async () => {
    seedTree(
      [collection('col-2', 'Widgets API')],
      [
        folder('folder-3', 'col-2', null, 'Top'),
        request('req-4', 'col-2', 'folder-3', 'List widgets'),
      ],
    );
    (
      control as unknown as { collectionsGetRequest: typeof control.collectionsGetRequest }
    ).collectionsGetRequest = async (id: string) => savedRequest(id);
    await loadSavedRequest('req-4');
    expect(savedRequestCache('req-4')).not.toBeNull();

    (control as unknown as { collectionsList: typeof control.collectionsList }).collectionsList =
      async () => ({
        collections: [],
        items: [],
      });

    await refreshApiQuery(apiCollectionsTreeKey);
    reconcileTree();

    expect(savedRequestCache('req-4')).toBeNull();
  });
});
