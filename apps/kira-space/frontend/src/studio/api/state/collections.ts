import type {
  CollectionItemKind,
  CollectionItemProtocol,
  CollectionItemSummary,
  CollectionSummary,
  GrpcSavedRequest,
  HttpSavedRequest,
  ImportResult,
} from '@shared/domain/collections';
import { defaultGrpcSavedRequest, defaultHttpSavedRequest } from '@shared/domain/collections';
import { useMutation, useQuery } from '@tanstack/vue-query';
import { joinSentences, t } from '@theme/i18n';
import { refDebounced } from '@vueuse/core';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { matchesQuery } from '@workbench/behaviour/match';
import { usePersistedState } from '@workbench/behaviour/persisted';
import { TIMING } from '@workbench/behaviour/timing';
import { errorText } from '@workbench/bridge/codedError';
import { logWarn } from '@workbench/bridge/log';
import { queryClient } from '@workbench/state/queryClient';
import { defineStore } from 'pinia';
import { computed, reactive, toRef, toRefs, watch } from 'vue';
import { control } from '../../bridge/control';
import { guardedSavedWrite } from '../../state/guardedSavedWrite';
import { type Placement, topmost } from '../collectionDrop';
import {
  openCollectionGrpcRequestTab,
  openCollectionRequestTab,
  patchGrpcRequestTabState,
  patchHttpRequestTabState,
  remapRequestTabItems,
  syncRequestTabNames,
} from '../tabs';
import {
  type ApiCollectionsTree,
  apiCollectionsTreeKey,
  apiCollectionsTreeQueryOptions,
  apiSavedGrpcRequestKey,
  apiSavedRequestKey,
  loadSavedGrpcRequest,
  loadSavedRequest,
  reconcileTree,
  refreshApiQuery,
} from './apiQueries';
import { collectionKey, itemKey } from './collectionKeys';
import { useCollectionSelectionStore } from './collectionSelection';
import { useSaveRequestDialogStore } from './saveRequestDialog';

// Api's tree store. Studio's tree is lazy because its data is remote; a collections tree is rows in a
// local SQLite table, listable in one call, so `visibleRows` is a pure computed over one array. Do not
// copy Studio's children cache, loading set, search debounce or "cached nodes only" note.

/** The row TreeHost renders. Four structural members (key/depth/hasChildren/expanded — TreeHost's
 *  own StickyRowLike contract) plus seven of its own, against TreeRowVm's fourteen: connectionId,
 *  color, status, statusDetail, groupKind, badges, loading and error have no meaning here. The
 *  mechanics generalize; the rows do not. */
export interface CollectionRowVm {
  key: string;
  depth: number;
  hasChildren: boolean;
  expanded: boolean;
  kind: 'collection' | 'folder' | 'request';
  id: string;
  collectionId: string;
  parentId: string | null;
  name: string;
  /** Requests only — the row's leading chip. */
  method: string;
  /** Requests only — searched, never shown. */
  url: string;
  /** 'http' for existing rows (the column's SQL default); meaningless for a folder or collection row. */
  protocol: CollectionItemProtocol;
  matched: boolean;
}

function rowMatches(name: string, url: string, query: string): boolean {
  if (!query) return false;
  return matchesQuery(name, query) || matchesQuery(url, query);
}

// A saved request's dirty-comparison cache and its orphan status both live in the
// apiSavedRequest(Grpc)Key query now (null data === confirmed orphan, undefined === not loaded yet,
// apiQueries.ts's own convention), not a second local Record.
interface CollectionsState {
  search: string;
  /** The row key whose label is currently an inline rename input, if any. */
  renamingKey: string | null;
  busy: boolean;
  importResult: ImportResult | null;
  /** "N secret values were not written to the file": set after an export that stripped at least one, shown beside the import report strip. */
  exportWarning: string | null;
}

// ---- saving a request into a collection ----
//
// The dialog's open/tabId/suggestedName/payload state lives in `useSaveRequestDialogStore`.
// `submitSaveDialog` stays here: it reaches into the tree's load/reveal/cache machinery, so a split would
// leave two stores calling each other for everything that matters.

export const useCollectionsStore = defineStore('collections', () => {
  const selection = useCollectionSelectionStore();
  const state = reactive<CollectionsState>({
    search: '',
    renamingKey: null,
    busy: false,
    importResult: null,
    exportWarning: null,
  });

  // A tree mutation's (create/rename/delete/duplicate/save/import/export) own failure message,
  // shown in ImportReportStrip. Every write runs on it, so a failed write never leaves the row
  // as it was with nothing telling the user why. Cleared on the next attempt that succeeds.
  // queryClient is explicit: unit tests build this store without an app.
  const surface = useTaskAction({ queryClient });

  // Expanded keys survive a reload (the whole tree is in memory, so restoring is just a key set).
  const expandedKeys = usePersistedState<string[]>('kira.api.expanded', []);
  const expandedSet = {
    has: (key: string): boolean => expandedKeys.value.includes(key),
    add(key: string): void {
      if (!expandedKeys.value.includes(key)) expandedKeys.value = [...expandedKeys.value, key];
    },
    delete(key: string): void {
      expandedKeys.value = expandedKeys.value.filter((k) => k !== key);
    },
  };

  function dismissError(): void {
    surface.reset();
  }

  // The tree is TanStack Query's cache. This observer is app-lifetime (owned by the setup store's effect
  // scope) so `invalidateQueries` always has an active observer. `queryClient` is passed explicitly:
  // main.ts creates stores before `app.use(VueQueryPlugin)`, and unit tests mount no app.
  const treeQuery = useQuery(apiCollectionsTreeQueryOptions(), queryClient);

  const collections = computed<CollectionSummary[]>(() => treeQuery.data.value?.collections ?? []);
  const items = computed<CollectionItemSummary[]>(() => treeQuery.data.value?.items ?? []);
  const loaded = computed(() => treeQuery.data.value !== undefined);
  // A rename made in another window reaches this one only as a tree refresh: bound tabs follow it
  // here, or Save in this window would write the old name back.
  watch(items, (list) => syncRequestTabNames(list));
  /** Surfaces a failed initial/refetch List, as the error surface does for a mutation failure (ImportReportStrip.vue). */
  const treeLoadError = computed(() =>
    treeQuery.error.value ? errorText(treeQuery.error.value) : null,
  );

  /** Every tree mutation refreshes this one key then reconciles: `reconcileTree` drops cached saved-request
   *  queries whose item is gone and evicts collection-scope variables queries whose collection is gone,
   *  for local mutations and remote pushes alike. */
  async function afterTreeListChange(): Promise<void> {
    await refreshApiQuery(apiCollectionsTreeKey);
    reconcileTree();
  }

  // ---- the row model ----

  /** `childrenOf` is called per row per level by `visibleRows` and `subtreeMatches`, so filtering and sorting
   *  the flat `items` each call was O(N^2) per keystroke. Built once per `items` change, keyed by
   *  collectionId+parentId, each bucket pre-sorted. */
  const childrenIndex = computed<Map<string, CollectionItemSummary[]>>(() => {
    const index = new Map<string, CollectionItemSummary[]>();
    for (const item of items.value) {
      const key = `${item.collectionId}\x00${item.parentId ?? ''}`;
      const bucket = index.get(key);
      if (bucket) bucket.push(item);
      else index.set(key, [item]);
    }
    for (const bucket of index.values()) bucket.sort((a, b) => a.sortOrder - b.sortOrder);
    return index;
  });

  function childrenOf(collectionId: string, parentId: string | null): CollectionItemSummary[] {
    return childrenIndex.value.get(`${collectionId}\x00${parentId ?? ''}`) ?? [];
  }

  // 150ms debounce (`TIMING.search`) as elsewhere: `state.search` stays immediate so the input never
  // stutters, and `activeSearchQuery`/`visibleRows` read the debounced value (one recompute per pause).
  const debouncedSearch = refDebounced(toRef(state, 'search'), TIMING.search);

  /** Lower-cased once per render rather than per row. '' means "no search active". */
  const activeSearchQuery = computed(() => debouncedSearch.value.trim().toLowerCase());

  /** True when this subtree contains a match, so an ancestor of a hit still renders. Finding 14: a
   *  request row can never have children (only a folder or collection can), so it skips the
   *  childrenOf lookup entirely rather than querying an index bucket that can only ever be empty. */
  function subtreeMatches(item: CollectionItemSummary, query: string): boolean {
    if (rowMatches(item.name, item.url, query)) return true;
    if (item.kind === 'request') return false;
    return childrenOf(item.collectionId, item.id).some((child) => subtreeMatches(child, query));
  }

  const visibleRows = computed<CollectionRowVm[]>(() => {
    const query = activeSearchQuery.value;
    const rows: CollectionRowVm[] = [];

    const pushItems = (collectionId: string, parentId: string | null, depth: number): void => {
      for (const item of childrenOf(collectionId, parentId)) {
        if (query && !subtreeMatches(item, query)) continue;
        const children = childrenOf(collectionId, item.id);
        // While a query is active every ancestor of a match renders expanded **without mutating
        // `expanded`**, so clearing the search restores exactly the shape the user had.
        const expanded = query ? true : expandedSet.has(itemKey(item.id));
        rows.push({
          key: itemKey(item.id),
          depth,
          hasChildren: item.kind === 'folder' && children.length > 0,
          expanded,
          kind: item.kind,
          id: item.id,
          collectionId,
          parentId,
          name: item.name,
          method: item.method,
          url: item.url,
          protocol: item.protocol,
          matched: rowMatches(item.name, item.url, query),
        });
        if (item.kind === 'folder' && expanded) pushItems(collectionId, item.id, depth + 1);
      }
    };

    for (const collection of collections.value) {
      const children = childrenOf(collection.id, null);
      const hasMatch = !query || children.some((child) => subtreeMatches(child, query));
      if (query && !hasMatch && !rowMatches(collection.name, '', query)) continue;
      const expanded = query ? true : expandedSet.has(collectionKey(collection.id));
      rows.push({
        key: collectionKey(collection.id),
        depth: 0,
        hasChildren: children.length > 0,
        expanded,
        kind: 'collection',
        id: collection.id,
        collectionId: collection.id,
        parentId: null,
        name: collection.name,
        method: '',
        url: '',
        protocol: 'http',
        matched: rowMatches(collection.name, '', query),
      });
      if (expanded) pushItems(collection.id, null, 1);
    }
    return rows;
  });

  // ---- selection and expansion ----

  function toggleRow(row: CollectionRowVm): void {
    if (!row.hasChildren) return;
    if (expandedSet.has(row.key)) expandedSet.delete(row.key);
    else expandedSet.add(row.key);
  }

  function expandRow(row: CollectionRowVm): void {
    if (row.hasChildren) expandedSet.add(row.key);
  }

  function collapseRow(row: CollectionRowVm): void {
    expandedSet.delete(row.key);
  }

  /** Every ancestor of an item, so a new row is visible without expanding to it. Walks parent ids, not the
   *  row model, which may not hold the row yet. Called after a mutation's `mutateAsync`: the cache is fresh
   *  but the reactive `items` may lag a macrotask (`notifyManager` batching), so read the cache directly. */
  function revealItem(collectionId: string, itemId: string | null): void {
    expandedSet.add(collectionKey(collectionId));
    const currentItems =
      queryClient.getQueryData<ApiCollectionsTree>(apiCollectionsTreeKey)?.items ?? [];
    let cursor = itemId;
    while (cursor) {
      const item = currentItems.find((row) => row.id === cursor);
      if (!item) return;
      expandedSet.add(itemKey(item.id));
      cursor = item.parentId;
    }
  }

  // ---- mutations ----
  //
  // Each re-lists rather than patching local arrays: the tree is one call and a pure computed, so a re-list
  // is simpler and cannot drift from what Go stored. Inline rename is the naming step for all three creation
  // paths, replacing a prompt dialog this app lacks and matching VS Code's explorer.

  const createCollectionMutation = useMutation(
    {
      mutationKey: ['apiCollectionsTree', 'createCollection'],
      mutationFn: () => control.collectionsCreateCollection(t('common.newCollection.label')),
      onSuccess: afterTreeListChange,
    },
    queryClient,
  );

  async function createCollection(): Promise<void> {
    await surface.run(async () => {
      const collection = await createCollectionMutation.mutateAsync();
      selection.selectOnly(collectionKey(collection.id));
    });
  }

  const createItemMutation = useMutation(
    {
      mutationKey: ['apiCollectionsTree', 'createItem'],
      mutationFn: (args: {
        collectionId: string;
        parentId: string | null;
        kind: CollectionItemKind;
      }) =>
        control.collectionsCreateItem({
          collectionId: args.collectionId,
          parentId: args.parentId,
          kind: args.kind,
          name:
            args.kind === 'folder'
              ? t('studio.api.collections.newFolder.label')
              : t('studio.api.common.newRequest.label'),
        }),
      onSuccess: afterTreeListChange,
    },
    queryClient,
  );

  async function createItem(
    collectionId: string,
    parentId: string | null,
    kind: CollectionItemKind,
  ): Promise<void> {
    await surface.run(async () => {
      const item = await createItemMutation.mutateAsync({ collectionId, parentId, kind });
      revealItem(collectionId, parentId);
      selection.selectOnly(itemKey(item.id));
    });
  }

  const createGrpcItemMutation = useMutation(
    {
      mutationKey: ['apiCollectionsTree', 'createGrpcItem'],
      mutationFn: (args: { collectionId: string; parentId: string | null }) =>
        control.collectionsCreateGrpcItem({
          collectionId: args.collectionId,
          parentId: args.parentId,
          name: t('shared.grpc.newRequest.title'),
        }),
      onSuccess: afterTreeListChange,
    },
    queryClient,
  );

  /** gRPC sibling of `createItem`: always a request, never a folder. */
  async function createGrpcItem(collectionId: string, parentId: string | null): Promise<void> {
    await surface.run(async () => {
      const item = await createGrpcItemMutation.mutateAsync({ collectionId, parentId });
      revealItem(collectionId, parentId);
      selection.selectOnly(itemKey(item.id));
    });
  }

  function beginRename(row: CollectionRowVm): void {
    selection.selectOnly(row.key);
    state.renamingKey = row.key;
  }

  function cancelRename(): void {
    state.renamingKey = null;
  }

  const renameRowMutation = useMutation(
    {
      mutationKey: ['apiCollectionsTree', 'rename'],
      mutationFn: (args: { id: string; target: 'collection' | 'item'; name: string }) =>
        control.collectionsRename(args.id, args.target, args.name),
      onSuccess: afterTreeListChange,
    },
    queryClient,
  );

  /** Renames the row in its file. Bound tabs follow through the tree refresh. */
  async function renameRow(row: CollectionRowVm, name: string): Promise<void> {
    state.renamingKey = null;
    await surface.run(async () => {
      const target = row.kind === 'collection' ? 'collection' : 'item';
      await renameRowMutation.mutateAsync({ id: row.id, target, name });
    });
  }

  const moveRowsMutation = useMutation(
    {
      mutationKey: ['apiCollectionsTree', 'moveItems'],
      mutationFn: (args: { itemIds: string[]; placement: Placement }) =>
        control.collectionsMoveItems({ itemIds: args.itemIds, ...args.placement }),
      onSuccess: afterTreeListChange,
    },
    queryClient,
  );

  /** Moves requests and folders, each with its subtree, to `placement`, keeping order. A move into another
   *  collection file makes new rows: open tabs and the selection follow. Returns whether it moved. */
  async function moveRows(itemIds: readonly string[], placement: Placement): Promise<boolean> {
    return surface.run(async () => {
      const moved = await moveRowsMutation.mutateAsync({ itemIds: [...itemIds], placement });
      remapRequestTabItems(moved);
      revealItem(placement.collectionId, placement.parentId);
      const keys = itemIds.map((id) => itemKey(moved[id] ?? id));
      selection.selectMany(keys, keys[0]);
    });
  }

  const reorderCollectionsMutation = useMutation(
    {
      mutationKey: ['apiCollectionsTree', 'reorderCollections'],
      mutationFn: (ids: string[]) => control.collectionsReorderCollections(ids),
      onSuccess: afterTreeListChange,
    },
    queryClient,
  );

  /** Applies a whole-list collection order. Returns whether it saved. */
  async function reorderCollections(ids: readonly string[]): Promise<boolean> {
    return surface.run(() => reorderCollectionsMutation.mutateAsync([...ids]));
  }

  /** Moves rows to the root of another collection. Returns whether it moved. */
  function moveRowsToCollection(
    rows: readonly CollectionRowVm[],
    collectionId: string,
  ): Promise<boolean> {
    return moveRows(
      rows.map((r) => r.id),
      { collectionId, parentId: null, beforeId: null },
    );
  }

  /** Creates a collection, moves the rows into it, and opens the new collection for naming. */
  async function moveRowsToNewCollection(rows: readonly CollectionRowVm[]): Promise<void> {
    // The move runs its own task: nested runs on one surface would let the outer settle over it.
    let createdId: string | null = null;
    const created = await surface.run(async () => {
      createdId = (await createCollectionMutation.mutateAsync()).id;
    });
    if (!created || createdId === null) return;
    if (!(await moveRowsToCollection(rows, createdId))) return;
    state.renamingKey = collectionKey(createdId);
  }

  /** Every item id a delete of `row` also removes: the row's subtree, read from the cache because
   *  the reactive `items` computed can lag it by one macrotask. */
  function subtreeItemIds(row: CollectionRowVm): string[] {
    if (row.kind === 'request') return [row.id];
    const currentItems =
      queryClient.getQueryData<ApiCollectionsTree>(apiCollectionsTreeKey)?.items ?? [];
    if (row.kind === 'collection') {
      return currentItems.filter((item) => item.collectionId === row.id).map((item) => item.id);
    }
    const ids: string[] = [row.id];
    const stack: string[] = [row.id];
    while (stack.length > 0) {
      const parentId = stack.pop() as string;
      for (const child of currentItems.filter(
        (item) => item.collectionId === row.collectionId && item.parentId === parentId,
      )) {
        ids.push(child.id);
        if (child.kind === 'folder') stack.push(child.id);
      }
    }
    return ids;
  }

  const deleteRowsMutation = useMutation(
    {
      mutationKey: ['apiCollectionsTree', 'delete'],
      mutationFn: (args: { collectionIds: string[]; itemIds: string[] }) =>
        control.collectionsDeleteMany(args),
      onSuccess: afterTreeListChange,
    },
    queryClient,
  );

  /** What deleting `rows` removes: the topmost rows, and every item id their subtrees hold. */
  function planDelete(rows: readonly CollectionRowVm[]): {
    top: CollectionRowVm[];
    itemIds: Set<string>;
  } {
    const top = topmost(rows, items.value);
    const itemIds = new Set<string>();
    for (const row of top) for (const id of subtreeItemIds(row)) itemIds.add(id);
    return { top, itemIds };
  }

  /** Deletes `rows` with their subtrees in one call. */
  async function deleteRows(rows: readonly CollectionRowVm[]): Promise<void> {
    const { top, itemIds } = planDelete(rows);
    if (top.length === 0) return;
    await surface.run(async () => {
      await deleteRowsMutation.mutateAsync({
        collectionIds: top.filter((r) => r.kind === 'collection').map((r) => r.id),
        itemIds: top.filter((r) => r.kind !== 'collection').map((r) => r.id),
      });
      // A request tab stays open as an editing surface; its cached saved request goes, so the tab
      // reads as unsaved. null is the orphan marker, written for every descendant explicitly.
      for (const id of itemIds) {
        queryClient.setQueryData(apiSavedRequestKey(id), null);
        queryClient.setQueryData(apiSavedGrpcRequestKey(id), null);
      }
    });
  }

  /** Duplicating a folder copies the folder alone, a request copies its saved request. */
  async function duplicateRow(row: CollectionRowVm): Promise<void> {
    const name = t('studio.api.collections.copyName.label', { name: row.name });
    await surface.run(async () => {
      if (row.kind === 'folder') {
        await control.collectionsCreateItem({
          collectionId: row.collectionId,
          parentId: row.parentId,
          kind: 'folder',
          name,
        });
      } else if (row.protocol === 'grpc') {
        const saved = await loadSavedGrpcRequest(row.id);
        if (!saved) throw new Error(t('studio.api.collections.requestGone.error'));
        await control.collectionsCreateGrpcItem({
          collectionId: row.collectionId,
          parentId: row.parentId,
          name,
          request: saved,
        });
      } else {
        const saved = await loadSavedRequest(row.id);
        if (!saved) throw new Error(t('studio.api.collections.requestGone.error'));
        await control.collectionsCreateItem({
          collectionId: row.collectionId,
          parentId: row.parentId,
          kind: 'request',
          name,
          request: saved,
        });
      }
      await afterTreeListChange();
    });
  }

  /** Opens a request row into its tab (reusing one already bound to the row). A row deleted between
   *  the tree listing and the fetch loads as `null` and opens as a brand-new
   *  saved row; any other load failure lands in the error surface and opens nothing. A gRPC row
   *  opens the 'grpc-request' kind, which the protocol column alone tells apart. */
  async function openRequestRow(row: CollectionRowVm): Promise<void> {
    await surface.run(async () => {
      if (row.protocol === 'grpc') {
        const saved = (await loadSavedGrpcRequest(row.id)) ?? defaultGrpcSavedRequest();
        openCollectionGrpcRequestTab(row.id, row.name, saved);
      } else {
        const saved = (await loadSavedRequest(row.id)) ?? defaultHttpSavedRequest();
        openCollectionRequestTab(row.id, row.name, saved);
      }
    });
  }

  /** Creates the row, caches it as the tab's saved side, and binds the tab to it. Resolves to the
   *  failure message (also set on the error surface) so the dialog can show it itself, null on success. */
  async function submitSaveDialog(
    collectionId: string,
    parentId: string | null,
    name: string,
  ): Promise<string | null> {
    const saveDialogStore = useSaveRequestDialogStore();
    const { tabId, payload } = saveDialogStore;
    if (!tabId || !payload) return null;

    let failure: unknown = null;
    const ok = await surface.run(async () => {
      try {
        if (payload.protocol === 'grpc') {
          const item = await control.collectionsCreateGrpcItem({
            collectionId,
            parentId,
            name,
            request: payload.request,
          });
          queryClient.setQueryData(apiSavedGrpcRequestKey(item.id), payload.request);
          try {
            await control.grpcHistoryAdopt(tabId, item.id);
          } catch (err) {
            logWarn('collections', 'adopting grpc call history into the saved request failed', err);
          }
          patchGrpcRequestTabState(tabId, { itemId: item.id, name });
          await afterTreeListChange();
          revealItem(collectionId, parentId);
          saveDialogStore.closeSaveDialog(true);
          return;
        }

        const item = await control.collectionsCreateItem({
          collectionId,
          parentId,
          kind: 'request',
          name,
          request: payload.request,
        });
        queryClient.setQueryData(apiSavedRequestKey(item.id), payload.request);
        // A scratch tab's response history follows it into the collection, before the tab's `itemId` is
        // patched. Best-effort, like the Go-side Record call: Save as... must succeed regardless.
        // ResponsePane.vue's watch on `tab.state.itemId` refetches under the new scope once the patch
        // lands (http/** may not import views/**, so it cannot be triggered here).
        try {
          await control.historyAdopt(tabId, item.id);
        } catch (err) {
          logWarn('collections', 'adopting response history into the saved request failed', err);
        }
        // The tab is now bound to a real row, so its title becomes the saved name and Save stops
        // falling back to Save as…
        patchHttpRequestTabState(tabId, { itemId: item.id, name });
        await afterTreeListChange();
        revealItem(collectionId, parentId);
        saveDialogStore.closeSaveDialog(true);
      } catch (err) {
        failure = err;
        throw err;
      }
    });
    return ok ? null : errorText(failure);
  }

  /** Save — writes an already-bound request back to its own row. */
  async function saveRequest(
    itemId: string,
    name: string,
    request: HttpSavedRequest,
    seen: HttpSavedRequest | null = null,
  ): Promise<boolean> {
    let wrote = false;
    const ok = await surface.run(async () => {
      // Decision 3: `seen` is the request the tab last synced with, `name` the item name it holds
      // (bound tabs follow a rename, so a name that differs in the file is one this window never
      // saw); an item another window saved or renamed since asks before it is overwritten, and
      // declining keeps the edit unsaved.
      const saved = await guardedSavedWrite((guarded) =>
        control.collectionsSaveRequest(
          itemId,
          name,
          request,
          guarded && seen ? { request: seen, name } : undefined,
        ),
      );
      if (saved === undefined) return;
      // The cache is the dirty comparison's saved side, so it must move in step with the write or
      // the mark would stay lit after a successful save.
      queryClient.setQueryData(apiSavedRequestKey(itemId), request);
      await afterTreeListChange();
      wrote = true;
    });
    return ok && wrote;
  }

  /** saveRequest's own gRPC sibling. */
  async function saveGrpcRequest(
    itemId: string,
    name: string,
    request: GrpcSavedRequest,
    seen: GrpcSavedRequest | null = null,
  ): Promise<boolean> {
    let wrote = false;
    const ok = await surface.run(async () => {
      const saved = await guardedSavedWrite((guarded) =>
        control.collectionsSaveGrpcRequest(
          itemId,
          name,
          request,
          guarded && seen ? { request: seen, name } : undefined,
        ),
      );
      if (saved === undefined) return;
      queryClient.setQueryData(apiSavedGrpcRequestKey(itemId), request);
      await afterTreeListChange();
      wrote = true;
    });
    return ok && wrote;
  }

  // ---- import ----

  /** Opens the native file dialog and imports the chosen files (collections and environments, each
   *  independent). Only paths cross the bridge: Go opens the file, since a 10-50 MB collection through
   *  the control plane is 20-100 serial round trips and above 64 MiB an unattributable refusal.
   *  Returns false when cancelled. */
  async function importPostman(): Promise<boolean> {
    // Re-entry guard: the panel button used to disable itself while `busy`, but it moved to the menu bar,
    // which has no such state. Overlapping imports would interleave their `afterTreeListChange()`/report writes.
    if (state.busy) return false;
    const chosen = await control.filesChooseOpenMany({
      title: t('studio.api.collections.import.title'),
      filters: [{ name: t('studio.api.collections.postmanFilter.label'), extensions: ['json'] }],
    });
    if (chosen.canceled || !chosen.files?.length) return false;
    const paths = chosen.files.map((f) => f.path);

    // The panel header action is disabled with a spinner rather than joining the op log: that machinery is
    // per tab (ViewChrome + `useRunState`) and an import from the left panel has no tab.
    state.busy = true;
    let imported = false;
    try {
      await surface.run(async () => {
        const result = await control.collectionsImport(paths);
        state.importResult = {
          files: result.files.map((f) => ({
            ...f,
            collection: f.collection && { ...f.collection, warnings: f.collection.warnings ?? [] },
            environment: f.environment && {
              ...f.environment,
              warnings: f.environment.warnings ?? [],
            },
          })),
        };
        const first = result.files.find((f) => f.collection)?.collection;
        if (first) {
          expandedSet.add(collectionKey(first.collectionId));
          selection.selectOnly(collectionKey(first.collectionId));
        }
        imported = true;
      });
    } finally {
      // Always reloads, success or failure, before clearing `busy`: a partial import's rows must show immediately.
      await afterTreeListChange();
      state.busy = false;
    }
    return imported;
  }

  function dismissReport(): void {
    state.importResult = null;
  }

  function dismissExportWarning(): void {
    state.exportWarning = null;
  }

  // ---- export ----

  /** Opens the native save dialog and writes the collection as Collection v2.1 JSON. Only the path crosses
   *  the bridge; Go writes the file. Returns false when cancelled. A secret exports valueless;
   *  `ExportReport.secretCount` surfaces that once. v2.1 cannot represent a gRPC request, so Go's Export skips
   *  every `protocol='grpc'` item and reports `ExportReport.skippedGrpc`. */
  async function exportCollection(collectionId: string, name: string): Promise<boolean> {
    // Same re-entry guard as import: this `finally` would otherwise clear a running import's busy.
    if (state.busy) return false;
    // The extension Postman's own exporter writes, so the file is recognisable on disk and
    // re-importable without renaming.
    const chosen = await control.filesChooseSave(`${name}.postman_collection.json`);
    if (chosen.canceled || !chosen.filePath) return false;
    const filePath = chosen.filePath;
    state.busy = true;
    let exported = false;
    try {
      await surface.run(async () => {
        const report = await control.collectionsExport(collectionId, filePath);
        const notes: string[] = [];
        if (report.secretCount > 0) {
          notes.push(t('studio.api.collections.exportSecrets.body', { count: report.secretCount }));
        }
        if (report.skippedGrpc > 0) {
          notes.push(
            t('studio.api.collections.exportSkippedGrpc.body', { count: report.skippedGrpc }),
          );
        }
        state.exportWarning = notes.length > 0 ? joinSentences(...notes) : null;
        exported = true;
      });
    } finally {
      state.busy = false;
    }
    return exported;
  }

  // ---- lookups the panel, the menus and the request view all share ----

  function itemRecord(itemId: string): CollectionItemSummary | undefined {
    return items.value.find((item) => item.id === itemId);
  }

  /** The collection a tab's saved row belongs to, or '' for a scratch tab. Shared by both protocols; reads only `itemId`. */
  function collectionIdFor(tabState: { itemId: string | null }): string {
    if (!tabState.itemId) return '';
    return itemRecord(tabState.itemId)?.collectionId ?? '';
  }

  function collectionRecord(collectionId: string): CollectionSummary | undefined {
    return collections.value.find((c) => c.id === collectionId);
  }

  /** Every folder in a collection, in tree order, as `Folder / Subfolder` labels for the target picker. */
  function folderPaths(collectionId: string): { id: string; label: string }[] {
    const out: { id: string; label: string }[] = [];
    const walk = (parentId: string | null, prefix: string): void => {
      for (const item of childrenOf(collectionId, parentId)) {
        if (item.kind !== 'folder') continue;
        const label = prefix ? `${prefix} / ${item.name}` : item.name;
        out.push({ id: item.id, label });
        walk(item.id, label);
      }
    };
    walk(null, '');
    return out;
  }

  return {
    ...toRefs(state),
    error: surface.error,
    fail: surface.fail,
    expanded: expandedKeys,
    collections,
    items,
    loaded,
    treeLoadError,
    activeSearchQuery,
    visibleRows,
    toggleRow,
    expandRow,
    collapseRow,
    createCollection,
    createItem,
    createGrpcItem,
    openRequestRow,
    beginRename,
    cancelRename,
    renameRow,
    moveRows,
    reorderCollections,
    moveRowsToCollection,
    moveRowsToNewCollection,
    planDelete,
    deleteRows,
    duplicateRow,
    submitSaveDialog,
    saveRequest,
    saveGrpcRequest,
    importPostman,
    dismissReport,
    dismissExportWarning,
    dismissError,
    exportCollection,
    itemRecord,
    collectionIdFor,
    collectionRecord,
    folderPaths,
  };
});

export type { CollectionItemKind };
