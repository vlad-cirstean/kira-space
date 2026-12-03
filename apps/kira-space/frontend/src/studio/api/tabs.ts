import { fromSavedGrpcRequest, fromSavedRequest } from '@kira/api-core';
import type { GrpcSavedRequest, HttpSavedRequest } from '@shared/domain/collections';
import {
  defaultGrpcRequestTabState,
  type GrpcRequestTabState,
  grpcRequestTabStateSchema,
} from '@shared/domain/grpc';
import {
  defaultHttpRequestTabState,
  type HttpRequestTabState,
  httpRequestTabStateSchema,
} from '@shared/domain/http';
import {
  asGrpcRequestTab,
  asHttpRequestTab,
  type GrpcRequestTabRecord,
  type HttpRequestTabRecord,
} from '../../state/tabDomain';
import { type OpenTabResult, useTabsStore } from '../../state/tabs';
import { useVariablesMatrixStore } from './state/variablesMatrix';

// Tab helpers over the generic openTab/patchTabState primitives.

// Always a fresh tab: an HTTP request has no target to reuse by. `connectionId` is null; `path` is
// the constant 'request'.
export function openApiRequestTab(): string {
  return useTabsStore().openTab(
    'http-request',
    null,
    'request',
    () => defaultHttpRequestTabState(),
    {
      reuse: false,
    },
  ).id;
}

// Shared shape of openCollectionRequestTab and openCollectionGrpcRequestTab: find by itemId,
// activate, parse, openTab. They differ in kind, schema and converter.
function openSavedRequestTab<S extends { itemId: string | null }>(opts: {
  kind: 'http-request' | 'grpc-request';
  itemId: string;
  name: string;
  schema: { parse(v: unknown): S };
  defaults: S;
  fromSaved: Partial<S>;
}): OpenTabResult {
  const tabsStore = useTabsStore();
  const existing = tabsStore.tabs.find(
    (t) => t.kind === opts.kind && (t as unknown as { state: S }).state.itemId === opts.itemId,
  );
  if (existing) {
    tabsStore.activateTab(existing.id);
    return { id: existing.id, reused: true };
  }
  // The one boundary where a stored saved request becomes tab state, via TabKindDef.parseState;
  // fromSavedRequest/fromSavedGrpcRequest coerce the method.
  const state = opts.schema.parse({
    ...opts.defaults,
    ...opts.fromSaved,
    itemId: opts.itemId,
    name: opts.name,
  });
  return tabsStore.openTab(opts.kind, null, 'request', () => state, { reuse: false });
}

// Reuses the 'http-request' kind. `path` stays 'request': duplicateTab clears `itemId` but copies
// `path`, so a real path would make reuse activate the unsaved duplicate.
export function openCollectionRequestTab(
  itemId: string,
  name: string,
  saved: HttpSavedRequest,
): OpenTabResult {
  return openSavedRequestTab({
    kind: 'http-request',
    itemId,
    name,
    schema: httpRequestTabStateSchema,
    defaults: defaultHttpRequestTabState(),
    fromSaved: fromSavedRequest(saved),
  });
}

/**
 * Brings every bound request tab's name in line with the tree; an orphan keeps its last known name.
 */
export function syncRequestTabNames(items: readonly { id: string; name: string }[]): void {
  const nameById = new Map(items.map((item) => [item.id, item.name]));
  for (const tab of useTabsStore().tabs) {
    if (tab.kind === 'http-request') {
      const { itemId, name } = (tab as HttpRequestTabRecord).state;
      const next = itemId ? nameById.get(itemId) : undefined;
      if (next !== undefined && next !== name) patchHttpRequestTabState(tab.id, { name: next });
    } else if (tab.kind === 'grpc-request') {
      const { itemId, name } = (tab as GrpcRequestTabRecord).state;
      const next = itemId ? nameById.get(itemId) : undefined;
      if (next !== undefined && next !== name) patchGrpcRequestTabState(tab.id, { name: next });
    }
  }
}

// gRPC sibling of the openApiRequestTab family, same reasoning.
export function openGrpcRequestTab(): string {
  return useTabsStore().openTab(
    'grpc-request',
    null,
    'request',
    () => defaultGrpcRequestTabState(),
    {
      reuse: false,
    },
  ).id;
}

export function openCollectionGrpcRequestTab(
  itemId: string,
  name: string,
  saved: GrpcSavedRequest,
): OpenTabResult {
  return openSavedRequestTab({
    kind: 'grpc-request',
    itemId,
    name,
    schema: grpcRequestTabStateSchema,
    defaults: defaultGrpcRequestTabState(),
    fromSaved: fromSavedGrpcRequest(saved),
  });
}

// No skipUnchanged guard: an unchanged URL rewrite is too rare to be worth the comparison.
export function patchHttpRequestTabState(id: string, patch: Partial<HttpRequestTabState>): void {
  useTabsStore().patchTabState(id, 'http-request', patch, { skipUnchanged: false });
}

export function patchGrpcRequestTabState(id: string, patch: Partial<GrpcRequestTabState>): void {
  useTabsStore().patchTabState(id, 'grpc-request', patch, { skipUnchanged: false });
}

/** True when any open request tab is bound to one of `itemIds`. */
export function hasOpenRequestTab(itemIds: ReadonlySet<string>): boolean {
  return useTabsStore().tabs.some((tab) => {
    if (tab.kind !== 'http-request' && tab.kind !== 'grpc-request') return false;
    const { itemId } = (tab as HttpRequestTabRecord | GrpcRequestTabRecord).state;
    return itemId !== null && itemIds.has(itemId);
  });
}

/** A move into another collection file makes new rows: every tab bound to a moved row follows. */
export function remapRequestTabItems(moved: Readonly<Record<string, string>>): void {
  for (const tab of useTabsStore().tabs) {
    if (tab.kind === 'http-request') {
      const { itemId } = (tab as HttpRequestTabRecord).state;
      const next = itemId ? moved[itemId] : undefined;
      if (next && next !== itemId) patchHttpRequestTabState(tab.id, { itemId: next });
    } else if (tab.kind === 'grpc-request') {
      const { itemId } = (tab as GrpcRequestTabRecord).state;
      const next = itemId ? moved[itemId] : undefined;
      if (next && next !== itemId) patchGrpcRequestTabState(tab.id, { itemId: next });
    }
  }
}

export function findHttpRequestTab(id: string): HttpRequestTabRecord | null {
  return asHttpRequestTab(useTabsStore().tabs.find((t) => t.id === id));
}

export function findGrpcRequestTab(id: string): GrpcRequestTabRecord | null {
  return asGrpcRequestTab(useTabsStore().tabs.find((t) => t.id === id));
}

/**
 * The Variables tab (kind `environments`): one fixed-path tab, so the action focuses it. A
 * collection id points its default column there.
 */
export function openVariablesTab(collectionId?: string): OpenTabResult {
  if (collectionId) useVariablesMatrixStore().focusCollection(collectionId);
  return useTabsStore().openTab('environments', null, 'environments', () => ({}), { reuse: true });
}
