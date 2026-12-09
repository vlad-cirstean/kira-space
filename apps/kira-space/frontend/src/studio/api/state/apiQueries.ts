// Collections and saved-request caches; `initApiDataSync` turns `kira:api:dataChanged` and
// `kira:environments:changed` into invalidation. Observers lag a macrotask: after an `await`, read
// `queryClient.getQueryData(key)`.

import type {
  CollectionItemSummary,
  CollectionSummary,
  GrpcSavedRequest,
  HttpSavedRequest,
} from '@shared/domain/collections';
import { grpcSavedRequestSchema, httpSavedRequestSchema } from '@shared/domain/collections';
import type { ApiDataChange } from '@shared/protocol/events';
import { useQuery } from '@tanstack/vue-query';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import {
  applyDataChange,
  invalidateEffective,
  reconcileCollectionVariables,
} from '@workbench/environments/queries';
import { KEEP_WHILE_OPEN, queryClient, refreshQuery } from '@workbench/state/queryClient';
import type { MaybeRefOrGetter } from 'vue';
import { toValue } from 'vue';
import { control } from '../../bridge/control';

// ---- keys ----

export const apiCollectionsTreeKey = ['apiCollectionsTree'] as const;
export function apiSavedRequestKey(itemId: string) {
  return ['apiSavedRequest', itemId] as const;
}
export function apiSavedGrpcRequestKey(itemId: string) {
  return ['apiSavedGrpcRequest', itemId] as const;
}
// ---- query options ----

export interface ApiCollectionsTree {
  collections: CollectionSummary[];
  items: CollectionItemSummary[];
}

export function apiCollectionsTreeQueryOptions() {
  return {
    queryKey: apiCollectionsTreeKey,
    gcTime: KEEP_WHILE_OPEN,
    queryFn: async (): Promise<ApiCollectionsTree> => {
      const { collections, items } = await control.collectionsList();
      return { collections, items: items as CollectionItemSummary[] };
    },
  };
}

// `null` is a confirmed orphan (E_NOT_FOUND), `undefined` is not loaded; any other failure rethrows
// so a transient error never caches as "deleted".
function nullOnNotFound(err: unknown): null {
  if ((err as { code?: string }).code === 'E_NOT_FOUND') return null;
  throw err;
}

function apiSavedRequestQueryOptions(itemId: string) {
  return {
    queryKey: apiSavedRequestKey(itemId),
    gcTime: KEEP_WHILE_OPEN,
    queryFn: async (): Promise<HttpSavedRequest | null> => {
      try {
        return httpSavedRequestSchema.parse(await control.collectionsGetRequest(itemId));
      } catch (err) {
        return nullOnNotFound(err);
      }
    },
  };
}

/** apiSavedRequestQueryOptions' own gRPC sibling. */
function apiSavedGrpcRequestQueryOptions(itemId: string) {
  return {
    queryKey: apiSavedGrpcRequestKey(itemId),
    gcTime: KEEP_WHILE_OPEN,
    queryFn: async (): Promise<GrpcSavedRequest | null> => {
      try {
        return grpcSavedRequestSchema.parse(await control.collectionsGetGrpcRequest(itemId));
      } catch (err) {
        return nullOnNotFound(err);
      }
    },
  };
}

// Imperative loaders: cache-first, refetch when invalidated; query() replaces deprecated
// fetchQuery/ensureQueryData.

export function loadCollectionsTree(): Promise<ApiCollectionsTree> {
  return queryClient.query(apiCollectionsTreeQueryOptions());
}

export function loadSavedRequest(itemId: string): Promise<HttpSavedRequest | null> {
  return queryClient.query(apiSavedRequestQueryOptions(itemId));
}

export function loadSavedGrpcRequest(itemId: string): Promise<GrpcSavedRequest | null> {
  return queryClient.query(apiSavedGrpcRequestQueryOptions(itemId));
}

// ---- reconcilers: cross-window cache eviction ----

/**
 * After the tree refreshes: drop cached saved-request queries whose item is gone and
 * collection-scope variables queries whose collection is gone.
 */
export function reconcileTree(): void {
  const tree = queryClient.getQueryData<ApiCollectionsTree>(apiCollectionsTreeKey);
  if (!tree) return;
  const itemIds = new Set(tree.items.map((item) => item.id));
  const collectionIds = new Set(tree.collections.map((c) => c.id));

  for (const query of queryClient.getQueryCache().findAll({ queryKey: ['apiSavedRequest'] })) {
    const itemId = query.queryKey[1] as string;
    if (!itemIds.has(itemId)) queryClient.setQueryData(query.queryKey, null);
  }
  for (const query of queryClient.getQueryCache().findAll({ queryKey: ['apiSavedGrpcRequest'] })) {
    const itemId = query.queryKey[1] as string;
    if (!itemIds.has(itemId)) queryClient.setQueryData(query.queryKey, null);
  }
  // Item-scope history lists (`[domain, itemId, '']`) live until their item goes.
  for (const domain of ['httpHistory', 'grpcHistory']) {
    for (const query of queryClient.getQueryCache().findAll({ queryKey: [domain] })) {
      const itemId = query.queryKey[1] as string;
      if (itemId !== '' && !itemIds.has(itemId)) {
        queryClient.removeQueries({ queryKey: query.queryKey, exact: true });
      }
    }
  }
  reconcileCollectionVariables(collectionIds);
  // A collection's binding sits in the tree, so what a send reads may have changed.
  fireAndForget(invalidateEffective(), 'invalidateEffective');
}

// ---- the listener ----

async function handleApiDataChange(change: ApiDataChange): Promise<void> {
  switch (change.kind) {
    case 'tree':
      await refreshQuery(apiCollectionsTreeKey);
      reconcileTree();
      return;
    case 'savedRequest':
      // Only one of the two exists for an itemId; the other refresh is a no-op.
      await Promise.all([
        refreshQuery(apiSavedRequestKey(change.itemId)),
        refreshQuery(apiSavedGrpcRequestKey(change.itemId)),
      ]);
      return;
    case 'variables':
      await applyDataChange(change);
      // A reflection schema is keyed by the unresolved target, so a variable edit can change its
      // host.
      await queryClient.invalidateQueries({ queryKey: ['grpcSchema', 'reflection'] });
      return;
    default:
      await applyDataChange(change);
  }
}

let unsubscribeApiDataChanged: (() => void) | null = null;
let unsubscribeEnvironmentsChanged: (() => void) | null = null;

/**
 * Called once in main.ts's bootstrap(), before its Promise.all: needs no data and must be live
 * before any query exists.
 */
export function initApiDataSync(): void {
  unsubscribeApiDataChanged?.();
  unsubscribeEnvironmentsChanged?.();
  // A broadcast has no user action to show an error: log only.
  unsubscribeApiDataChanged = control.onApiDataChanged((event) => {
    fireAndForget(Promise.all(event.changes.map(handleApiDataChange)), 'apiDataChanged');
  });
  unsubscribeEnvironmentsChanged = control.onEnvironmentsChanged((event) => {
    fireAndForget(Promise.all(event.changes.map(handleApiDataChange)), 'environmentsChanged');
  });
}

// ---- composables (components only, dynamic keys) ----

export function useSavedRequest(itemId: MaybeRefOrGetter<string | null>) {
  return useQuery(
    () => ({
      ...apiSavedRequestQueryOptions(toValue(itemId) ?? ''),
      enabled: !!toValue(itemId),
    }),
    queryClient,
  );
}

/** useSavedRequest's own gRPC sibling. */
export function useSavedGrpcRequest(itemId: MaybeRefOrGetter<string | null>) {
  return useQuery(
    () => ({
      ...apiSavedGrpcRequestQueryOptions(toValue(itemId) ?? ''),
      enabled: !!toValue(itemId),
    }),
    queryClient,
  );
}
