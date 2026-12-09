// Collections and variables caches; `initApiDataSync` turns `kira:api:dataChanged` into
// invalidation. Observers lag a macrotask: after an `await`, read `queryClient.getQueryData(key)`.

import type {
  ApiAgentEnvironment,
  ApiConfigView,
  ApiUnlockResult,
  ApiVariableEdit,
} from '@shared/domain/apiConfig';
import type {
  CollectionItemSummary,
  CollectionSummary,
  GrpcSavedRequest,
  HttpSavedRequest,
} from '@shared/domain/collections';
import { grpcSavedRequestSchema, httpSavedRequestSchema } from '@shared/domain/collections';
import type { ApiEnvironment, ApiVariable, VariableScope } from '@shared/domain/variables';
import type { ApiDataChange } from '@shared/protocol/events';
import type { QueryKey } from '@tanstack/vue-query';
import { useQueries, useQuery } from '@tanstack/vue-query';
import { fireAndForget } from '@workbench/bridge/fireAndForget';
import { KEEP_WHILE_OPEN, queryClient } from '@workbench/state/queryClient';
import type { MaybeRefOrGetter } from 'vue';
import { computed, toValue } from 'vue';
import { control } from '../../bridge/control';

// ---- keys ----

export const apiCollectionsTreeKey = ['apiCollectionsTree'] as const;
export function apiSavedRequestKey(itemId: string) {
  return ['apiSavedRequest', itemId] as const;
}
export function apiSavedGrpcRequestKey(itemId: string) {
  return ['apiSavedGrpcRequest', itemId] as const;
}
export const apiEnvironmentsKey = ['apiEnvironments'] as const;
export const apiConfigKey = ['apiConfig'] as const;
const apiAgentAccessKey = ['apiAgentAccess'] as const;
export function apiVariablesKey(scope: VariableScope, ownerId: string) {
  return ['apiVariables', scope, ownerId] as const;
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

export function apiEnvironmentsQueryOptions() {
  return {
    queryKey: apiEnvironmentsKey,
    gcTime: KEEP_WHILE_OPEN,
    queryFn: (): Promise<ApiEnvironment[]> => control.variablesListEnvironments(),
  };
}

export function apiConfigQueryOptions() {
  return {
    queryKey: apiConfigKey,
    gcTime: KEEP_WHILE_OPEN,
    queryFn: (): Promise<ApiConfigView> => control.apiConfigView(),
  };
}

export function apiAgentAccessQueryOptions() {
  return {
    queryKey: apiAgentAccessKey,
    gcTime: KEEP_WHILE_OPEN,
    queryFn: (): Promise<ApiAgentEnvironment[]> => control.apiConfigAgentAccess(),
  };
}

function apiVariablesQueryOptions(scope: VariableScope, ownerId: string) {
  return {
    queryKey: apiVariablesKey(scope, ownerId),
    gcTime: KEEP_WHILE_OPEN,
    queryFn: (): Promise<ApiVariable[]> => control.variablesList(scope, ownerId),
  };
}

// Imperative loaders: cache-first, refetch when invalidated; query() replaces deprecated
// fetchQuery/ensureQueryData.

export function loadCollectionsTree(): Promise<ApiCollectionsTree> {
  return queryClient.query(apiCollectionsTreeQueryOptions());
}

export function loadEnvironments(): Promise<ApiEnvironment[]> {
  return queryClient.query(apiEnvironmentsQueryOptions());
}

/**
 * Returns `[]` for `ownerId === ''` without a fetch, as ensureVariablesLoaded does (scratch tab's
 * collection, or no active environment).
 */
export function loadVariableRows(scope: VariableScope, ownerId: string): Promise<ApiVariable[]> {
  if (ownerId === '') return Promise.resolve([]);
  return queryClient.query(apiVariablesQueryOptions(scope, ownerId));
}

export function loadSavedRequest(itemId: string): Promise<HttpSavedRequest | null> {
  return queryClient.query(apiSavedRequestQueryOptions(itemId));
}

export function loadSavedGrpcRequest(itemId: string): Promise<GrpcSavedRequest | null> {
  return queryClient.query(apiSavedGrpcRequestQueryOptions(itemId));
}

// Every invalidation goes through here; the second invalidate covers a fetch already in flight,
// which invalidateQueries skips when inactive.
export async function refreshApiQuery(queryKey: QueryKey): Promise<void> {
  const inFlight = queryClient.getQueryCache().find({ queryKey, exact: true })?.promise;
  await queryClient.invalidateQueries({ queryKey, exact: true });
  if (inFlight) {
    // Only settling matters; the fetch's own caller reports a failure.
    await inFlight.then(
      () => undefined,
      () => undefined,
    );
    await queryClient.invalidateQueries({ queryKey, exact: true });
  }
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
  for (const query of queryClient
    .getQueryCache()
    .findAll({ queryKey: ['apiVariables', 'collection'] })) {
    const collectionId = query.queryKey[2] as string;
    if (!collectionIds.has(collectionId)) {
      queryClient.removeQueries({ queryKey: query.queryKey, exact: true });
    }
  }
}

/** After the environments list refreshes: evict variables queries of gone environments. */
export function reconcileEnvironments(): void {
  const list = queryClient.getQueryData<ApiEnvironment[]>(apiEnvironmentsKey);
  if (!list) return;
  const ids = new Set(list.map((e) => e.id));
  for (const query of queryClient
    .getQueryCache()
    .findAll({ queryKey: ['apiVariables', 'environment'] })) {
    const environmentId = query.queryKey[2] as string;
    if (!ids.has(environmentId)) {
      queryClient.removeQueries({ queryKey: query.queryKey, exact: true });
    }
  }
}

// ---- the listener ----

async function handleApiDataChange(change: ApiDataChange): Promise<void> {
  switch (change.kind) {
    case 'tree':
      await refreshApiQuery(apiCollectionsTreeKey);
      reconcileTree();
      return;
    case 'savedRequest':
      // Only one of the two exists for an itemId; the other refresh is a no-op.
      await Promise.all([
        refreshApiQuery(apiSavedRequestKey(change.itemId)),
        refreshApiQuery(apiSavedGrpcRequestKey(change.itemId)),
      ]);
      return;
    case 'variables':
      await refreshApiQuery(apiVariablesKey(change.scope, change.ownerId));
      // A reflection schema is keyed by the unresolved target, so a variable edit can change its
      // host.
      await queryClient.invalidateQueries({ queryKey: ['grpcSchema', 'reflection'] });
      return;
    case 'environments':
      await Promise.all([refreshApiQuery(apiEnvironmentsKey), refreshApiQuery(apiAgentAccessKey)]);
      reconcileEnvironments();
      return;
    case 'config':
      await Promise.all([refreshApiQuery(apiConfigKey), refreshApiQuery(apiAgentAccessKey)]);
      return;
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

export function useVariableRows(scope: VariableScope, ownerId: MaybeRefOrGetter<string>) {
  return useQuery(
    () => ({
      ...apiVariablesQueryOptions(scope, toValue(ownerId)),
      enabled: toValue(ownerId) !== '',
    }),
    queryClient,
  );
}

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

/**
 * The Variables tab's data: the collection default's rows and each environment's, one query per
 * owner so an edit refetches one file.
 */
export function useVariableMatrix(
  collectionId: MaybeRefOrGetter<string>,
  environmentIds: MaybeRefOrGetter<readonly string[]>,
) {
  const results = useQueries(
    {
      queries: computed(() => [
        {
          ...apiVariablesQueryOptions('collection', toValue(collectionId)),
          enabled: toValue(collectionId) !== '',
        },
        ...toValue(environmentIds).map((id) => apiVariablesQueryOptions('environment', id)),
      ]),
    },
    queryClient,
  );
  const collection = computed<ApiVariable[]>(
    () => (results.value[0]?.data as ApiVariable[] | undefined) ?? [],
  );
  const environments = computed<Record<string, ApiVariable[]>>(() =>
    Object.fromEntries(
      toValue(environmentIds).map((id, i) => [
        id,
        (results.value[i + 1]?.data as ApiVariable[] | undefined) ?? [],
      ]),
    ),
  );
  return { collection, environments };
}

/** Refreshes what a variable edit touched: the view and its named files. */
async function applyEditedView(view: ApiConfigView, edits: ApiVariableEdit[]): Promise<void> {
  queryClient.setQueryData(apiConfigKey, view);
  const owners = new Map(edits.map((e) => [`${e.scope}:${e.ownerId}`, e]));
  await Promise.all([
    ...[...owners.values()].map((e) =>
      refreshApiQuery(apiVariablesKey(e.scope as VariableScope, e.ownerId)),
    ),
    refreshApiQuery(apiAgentAccessKey),
  ]);
}

/**
 * One call for any number of edits. Plain calls, not a mutation: secret values must not sit in a
 * mutation cache.
 */
export async function editVariables(edits: ApiVariableEdit[]): Promise<void> {
  await applyEditedView(await control.apiConfigEditVariables(edits), edits);
}

/** Unlock goes through the reveal gate; the outcome says whether it ran. */
export async function unlockVariables(
  edits: ApiVariableEdit[],
  confirmed: boolean,
): Promise<ApiUnlockResult['outcome']> {
  const result = await control.apiConfigUnlockVariables(edits, confirmed);
  if (result.outcome === 'done' && result.view) await applyEditedView(result.view, edits);
  return result.outcome;
}
