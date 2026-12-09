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
import type { Binding } from '@shared/domain/environments';
import { useMutation, useQuery } from '@tanstack/vue-query';
import { joinSentences, t } from '@theme/i18n';
import { refDebounced } from '@vueuse/core';
import { useTaskAction } from '@workbench/behaviour/asyncAction';
import { matchesQuery } from '@workbench/behaviour/match';
import { usePersistedState } from '@workbench/behaviour/persisted';
import { TIMING } from '@workbench/behaviour/timing';
import { errorText } from '@workbench/bridge/codedError';
import { logWarn } from '@workbench/bridge/log';
import { invalidateEffective } from '@workbench/environments/queries';
import { queryClient, refreshQuery } from '@workbench/state/queryClient';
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
} from './apiQueries';
import { collectionKey, itemKey } from './collectionKeys';
import { useCollectionSelectionStore } from './collectionSelection';
import { useSaveRequestDialogStore } from './saveRequestDialog';

// Api's tree store: collections are local SQLite rows listed in one call, so `visibleRows` is a
// pure computed; no lazy cache or search debounce.

/** The row TreeHost renders: its four structural members plus seven of its own. */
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
  method: string;
  url: string;
  /**
   * 'http' for existing rows (the column's SQL default); meaningless for folders and collections.
   */
  protocol: CollectionItemProtocol;
  matched: boolean;
}

function rowMatches(name: string, url: string, query: string): boolean {
  if (!query) return false;
  return matchesQuery(name, query) || matchesQuery(url, query);
}

// Dirty-comparison cache and orphan status of a saved request live in the apiSavedRequest(Grpc)Key
// query (null is a confirmed orphan, undefined not loaded).
interface CollectionsState {
  search: string;
  renamingKey: string | null;
  busy: boolean;
  importResult: ImportResult | null;
  /**
   * "N secret values were not written to the file": set after an export that stripped some, shown
   * beside the import report.
   */
  exportWarning: string | null;
}

// ---- saving a request into a collection ---- Dialog state is in `useSaveRequestDialogStore`;
// `submitSaveDialog` stays here for the tree's load/reveal/cache machinery.

export const useCollectionsStore = defineStore('collections', () => {
  const selection = useCollectionSelectionStore();
  const state = reactive<CollectionsState>({
    search: '',
    renamingKey: null,
    busy: false,
    importResult: null,
    exportWarning: null,
  });

  // A tree mutation's failure message, shown in ImportReportStrip, cleared on the next success.
  // `queryClient` is explicit: unit tests build this store without an app.
  const surface = useTaskAction({ queryClient });

  // Expanded keys survive a reload; the whole tree is in memory, so restoring is a key set.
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

  // The tree is TanStack Query's cache; this observer lives app-long so `invalidateQueries` always
  // has one. `queryClient` is explicit: main.ts creates stores before `app.use(VueQueryPlugin)`.
  const treeQuery = useQuery(apiCollectionsTreeQueryOptions(), queryClient);

  const collections = computed<CollectionSummary[]>(() => treeQuery.data.value?.collections ?? []);
  const items = computed<CollectionItemSummary[]>(() => treeQuery.data.value?.items ?? []);
  const loaded = computed(() => treeQuery.data.value !== undefined);
  // A rename in another window arrives only as a tree refresh: bound tabs follow it, or Save here
  // would write the old name back.
  watch(items, (list) => syncRequestTabNames(list));
  /** Surfaces a failed initial/refetch List, like the mutation error surface. */
  const treeLoadError = computed(() =>
    treeQuery.error.value ? errorText(treeQuery.error.value) : null,
  );

  /**
   * Every tree mutation refreshes this key then reconciles: `reconcileTree` drops cached queries
   * whose item or collection is gone, local or remote.
   */
  async function afterTreeListChange(): Promise<void> {
    await refreshQuery(apiCollectionsTreeKey);
    reconcileTree();
  }

  // ---- the row model ----

  /**
   * `childrenOf` runs per row per level; filtering `items` per call was O(N^2) per keystroke. Built
   * once per `items` change, buckets pre-sorted.
   */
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

  // 150ms debounce (`TIMING.search`): `state.search` stays immediate so the input never stutters;
  // `visibleRows` reads the debounced value.
  const debouncedSearch = refDebounced(toRef(state, 'search'), TIMING.search);

  const activeSearchQuery = computed(() => debouncedSearch.value.trim().toLowerCase());

  /**
   * True when the subtree contains a match, so an ancestor of a hit still renders. A request row
   * never has children.
   */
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
        // `expanded`**, so clearing the search restores the user's shape.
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

  /**
   * Every ancestor of an item, so a new row is visible. Reads the cache: after `mutateAsync`
   * reactive `items` may lag a macrotask.
   */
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

  // ---- mutations ---- Each mutation re-lists instead of patching, so the tree cannot drift from
  // Go; inline rename names all three creation paths.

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

  /** Bound tabs follow the rename through the tree refresh. */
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

  /**
   * Moves requests and folders with subtrees to `placement`, keeping order. A move into another
   * collection file makes new rows: open tabs and selection follow.
   */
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

  async function reorderCollections(ids: readonly string[]): Promise<boolean> {
    return surface.run(() => reorderCollectionsMutation.mutateAsync([...ids]));
  }

  const setEnvironmentMutation = useMutation(
    {
      mutationKey: ['apiCollectionsTree', 'setEnvironment'],
      mutationFn: (args: { collectionId: string; binding: Binding }) =>
        control.collectionsSetEnvironment(args.collectionId, args.binding),
      // The binding decides which environment Go reads for the collection's requests.
      onSuccess: async () => {
        await afterTreeListChange();
        await invalidateEffective();
      },
    },
    queryClient,
  );

  /** The collection's environment binding: 'off', 'active' or an environment stem. */
  async function setCollectionEnvironment(
    collectionId: string,
    binding: Binding,
  ): Promise<boolean> {
    return surface.run(() => setEnvironmentMutation.mutateAsync({ collectionId, binding }));
  }

  function moveRowsToCollection(
    rows: readonly CollectionRowVm[],
    collectionId: string,
  ): Promise<boolean> {
    return moveRows(
      rows.map((r) => r.id),
      { collectionId, parentId: null, beforeId: null },
    );
  }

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

  /**
   * Every item id a delete of `row` also removes, from the cache: reactive `items` can lag a
   * macrotask.
   */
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

  function planDelete(rows: readonly CollectionRowVm[]): {
    top: CollectionRowVm[];
    itemIds: Set<string>;
  } {
    const top = topmost(rows, items.value);
    const itemIds = new Set<string>();
    for (const row of top) for (const id of subtreeItemIds(row)) itemIds.add(id);
    return { top, itemIds };
  }

  async function deleteRows(rows: readonly CollectionRowVm[]): Promise<void> {
    const { top, itemIds } = planDelete(rows);
    if (top.length === 0) return;
    await surface.run(async () => {
      await deleteRowsMutation.mutateAsync({
        collectionIds: top.filter((r) => r.kind === 'collection').map((r) => r.id),
        itemIds: top.filter((r) => r.kind !== 'collection').map((r) => r.id),
      });
      // A request tab stays open as an editing surface; its cached saved request goes, so the tab
      // reads unsaved. null marks an orphan.
      for (const id of itemIds) {
        queryClient.setQueryData(apiSavedRequestKey(id), null);
        queryClient.setQueryData(apiSavedGrpcRequestKey(id), null);
      }
    });
  }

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

  /**
   * A row deleted since the listing opens as a new saved row; other load failures go to the error
   * surface. gRPC rows open 'grpc-request'.
   */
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

  /**
   * Resolves to the failure message (also on the error surface) so the dialog can show it, null on
   * success.
   */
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
        // A scratch tab's response history follows it into the collection before `itemId` is
        // patched; best-effort, so Save as... always succeeds. ResponsePane.vue refetches.
        try {
          await control.historyAdopt(tabId, item.id);
        } catch (err) {
          logWarn('collections', 'adopting response history into the saved request failed', err);
        }
        // The tab is now bound to a real row: its title becomes the saved name and Save stops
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

  async function saveRequest(
    itemId: string,
    name: string,
    request: HttpSavedRequest,
    seen: HttpSavedRequest | null = null,
  ): Promise<boolean> {
    let wrote = false;
    const ok = await surface.run(async () => {
      // `seen` is what the tab last synced with, `name` its item name; an item changed in another
      // window asks before overwrite.
      const saved = await guardedSavedWrite((guarded) =>
        control.collectionsSaveRequest(
          itemId,
          name,
          request,
          guarded && seen ? { request: seen, name } : undefined,
        ),
      );
      if (saved === undefined) return;
      // The cache is the dirty comparison's saved side: it must move with the write or the mark
      // stays lit.
      queryClient.setQueryData(apiSavedRequestKey(itemId), request);
      await afterTreeListChange();
      wrote = true;
    });
    return ok && wrote;
  }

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

  /**
   * Imports the chosen files (collections and environments, each independent). Only paths cross the
   * bridge: Go opens the file, since 10-50 MB over the control plane is 20-100 round trips.
   */
  async function importPostman(): Promise<boolean> {
    // Re-entry guard: overlapping imports would interleave `afterTreeListChange()`/report writes,
    // and the menu bar has no `busy` state.
    if (state.busy) return false;
    const chosen = await control.filesChooseOpenMany({
      title: t('studio.api.collections.import.title'),
      filters: [{ name: t('studio.api.collections.postmanFilter.label'), extensions: ['json'] }],
    });
    if (chosen.canceled || !chosen.files?.length) return false;
    const paths = chosen.files.map((f) => f.path);

    // The panel header disables with a spinner, not the op log: that is per tab (`useRunState`) and
    // a left-panel import has no tab.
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
      // Always reloads before clearing `busy`: a partial import's rows must show.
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

  /**
   * Writes Collection v2.1 JSON; only the path crosses the bridge. Secrets export valueless
   * (`ExportReport.secretCount`); v2.1 cannot hold gRPC, so Go skips `protocol='grpc'` items.
   */
  async function exportCollection(collectionId: string, name: string): Promise<boolean> {
    // Same re-entry guard as import: this `finally` would clear a running import's busy.
    if (state.busy) return false;
    // The extension Postman's own exporter writes, so the file is recognisable and re-importable.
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

  // ---- lookups shared by panel, menus and request view ----

  function itemRecord(itemId: string): CollectionItemSummary | undefined {
    return items.value.find((item) => item.id === itemId);
  }

  /** The collection a tab's saved row belongs to, or '' for a scratch tab. */
  function collectionIdFor(tabState: { itemId: string | null }): string {
    if (!tabState.itemId) return '';
    return itemRecord(tabState.itemId)?.collectionId ?? '';
  }

  function collectionRecord(collectionId: string): CollectionSummary | undefined {
    return collections.value.find((c) => c.id === collectionId);
  }

  /** Folders in tree order as `Folder / Subfolder` labels for the target picker. */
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
    setCollectionEnvironment,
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
