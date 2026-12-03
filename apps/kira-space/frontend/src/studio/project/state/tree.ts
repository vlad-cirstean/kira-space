import type {
  ConnectionColor,
  ConnectionStatus,
  ConnectionSummary,
} from '@shared/domain/connection';
import type { SavedFilterQuery } from '@shared/domain/queries';
import { type NodeKind, pathTail, type TreeNode } from '@shared/domain/tree';
import { EMPTY_VISIBILITY, type TreeVisibility } from '@shared/domain/treeFilter';
import { refDebounced } from '@vueuse/core';
import { matchesQuery } from '@workbench/behaviour/match';
import { TIMING } from '@workbench/behaviour/timing';
import { errorText } from '@workbench/bridge/codedError';
import { defineStore } from 'pinia';
import { computed, reactive, shallowReactive, toRefs } from 'vue';
import { control } from '../../bridge/control';
import { useConnectionsStore } from '../../state/connections';
import { useSchemaColumnsStore } from '../../state/schemaColumns';
import { reloadTabsForTarget } from '../../state/viewCommands';
import { isVisible, toSets, type VisibilitySets } from '../filter';
import { isLeafNode, labelForGroup, partitionChildren } from '../grouping';

export interface TreeRowVm {
  key: string;
  depth: number;
  connectionId: string;
  path: string;
  kind: NodeKind | 'connection' | 'group';
  /** Group rows only: the NodeKind this folder collects, for the icon and empty check (`kind` is always `'group'`). */
  groupKind?: NodeKind;
  name: string;
  hasChildren: boolean;
  detail?: string;
  badges?: string[];
  expanded: boolean;
  loading: boolean;
  error?: string;
  matched?: boolean;
  // Connection rows only.
  color?: ConnectionColor;
  status?: ConnectionStatus;
  statusDetail?: string | null;
}

// `database:kira_test/schema:app#function`: a real encoded path never contains '#' (`encodeURIComponent('#')`
// is '%23' and segments are `${kind}:${name}`), so this collides with no node or group path.
function groupPath(parentPath: string, kind: NodeKind): string {
  return `${parentPath}#${kind}`;
}

// The parent path a group's own Refresh/menu actions target — the inverse of groupPath().
export function groupParentPath(path: string): string {
  return path.slice(0, path.lastIndexOf('#'));
}

// Pure (no reactive read/write) — kept at module scope so every non-store caller (schemaColumns.ts,
// filterTree.ts, completion.ts, mongoFieldSample.ts, and both spec files) can import it directly,
// with no store instance needed just to format a key.
export function rowKey(connectionId: string, path: string): string {
  return `${connectionId}|${path}`;
}

interface SearchStats {
  incomplete: boolean;
}

// `sets` (checkbox filter) and `keyBrowser` (whether database/bucket rows are leaves) are
// per-connection facts computed once in searchResult and bundled so buildRows/buildNodeRow take one
// parameter instead of two more.
interface ConnectionView {
  sets: VisibilitySets;
  keyBrowser: boolean;
}

// Separate store from the tree's browsing/caching state: the "Saved filters" dialog's open/connectionId/focusPath
// (same split as `useSchemaDialogStore` in state/schemas.ts).
export const useFiltersDialogStore = defineStore('filtersDialog', () => {
  const filtersDialogState = reactive({
    open: false,
    connectionId: null as string | null,
    /** Row the dialog was invoked from: its ancestors pre-expand and it scrolls into view. */
    focusPath: null as string | null,
  });

  function openFiltersDialog(connectionId: string, focusPath?: string): void {
    filtersDialogState.open = true;
    filtersDialogState.connectionId = connectionId;
    filtersDialogState.focusPath = focusPath || null;
  }

  function closeFiltersDialog(): void {
    filtersDialogState.open = false;
    filtersDialogState.connectionId = null;
    filtersDialogState.focusPath = null;
  }

  return { ...toRefs(filtersDialogState), openFiltersDialog, closeFiltersDialog };
});

export const useTreeStore = defineStore('tree', () => {
  // key: `${connectionId}|${encodedPath}`; '' encodes the connection's root.
  // `children` is a nested shallowReactive: `treeState` stays a deep reactive() because expanded/loading
  // are Sets mutated in place, but `children` entries are only replaced or deleted whole, and a big
  // schema caches thousands of TreeNodes that deep-wrapping would not benefit.
  const treeState = reactive({
    children: shallowReactive({} as Record<string, TreeNode[]>),
    expanded: new Set<string>(),
    loading: new Set<string>(),
    errors: {} as Record<string, string>,
    visibility: {} as Record<string, TreeVisibility>,
    search: '',
    selected: null as string | null,
    /** Set by revealPath(); ProjectTree.vue watches it to scroll the row into view (Step 7b). */
    pendingScrollKey: null as string | null,
    /** Populated on demand for the tree's "Saved filters ▸" submenu (Step 13). */
    savedQueries: {} as Record<string, SavedFilterQuery[]>,
  });

  function selectRow(key: string): void {
    treeState.selected = key;
  }

  // Fetched right before opening a relation's context menu (never memoised — a saved filter can
  // be added/renamed/deleted between two right-clicks, and this is a fast local IPC round-trip).
  async function loadSavedQueries(connectionId: string, path: string): Promise<void> {
    treeState.savedQueries[rowKey(connectionId, path)] = await control.queriesList(
      connectionId,
      path,
    );
  }

  // Connection-scoped epoch, not a per-key token, bumped by `dropConnectionState`. A load in flight at
  // disconnect/delete must not write back: the drop cleared `children`/`errors`, and a late write undoes
  // that (`expand()`'s `if (treeState.children[k]) return` would treat the stale entry as loaded).
  const connectionEpoch = new Map<string, number>();
  function connectionEpochFor(connectionId: string): number {
    return connectionEpoch.get(connectionId) ?? 0;
  }

  // Per-key request token. Overlapping `loadChildren` calls for a row (e.g. Refresh during a load) need
  // sequencing: the last response won rather than the last issued, and the first call's `finally` cleared
  // `loading` early. Bumped per call; only the latest-token call may write children/errors or clear the spinner.
  const loadToken = new Map<string, number>();
  function nextLoadToken(k: string): number {
    const token = (loadToken.get(k) ?? 0) + 1;
    loadToken.set(k, token);
    return token;
  }
  function isLatestLoadToken(k: string, token: number): boolean {
    return loadToken.get(k) === token;
  }

  async function loadChildren(connectionId: string, path: string, refresh: boolean): Promise<void> {
    const k = rowKey(connectionId, path);
    const epoch = connectionEpochFor(connectionId);
    const token = nextLoadToken(k);
    treeState.loading.add(k);
    delete treeState.errors[k];
    try {
      const result = await control.treeChildren(connectionId, path, refresh);
      if (connectionEpochFor(connectionId) !== epoch || !isLatestLoadToken(k, token)) return;
      // `result.truncated` is unread on purpose: no level the project tree renders can truncate
      // (catalogs enumerate in one round trip; Redis/S3 stop at database/bucket). Only
      // views/browse/state.ts levels can, and it shows the strip.
      treeState.children[k] = result.nodes;
    } catch (err) {
      if (connectionEpochFor(connectionId) !== epoch || !isLatestLoadToken(k, token)) return;
      treeState.errors[k] = errorText(err);
    } finally {
      if (isLatestLoadToken(k, token)) treeState.loading.delete(k);
    }
  }

  // Single-flight (a presence check let two concurrent `expand()`s under one unloaded connection both issue
  // `filtersList`) and generation-guarded: `saveVisibility` bumps `visibilityGeneration`, so a `filtersList`
  // already in flight discards its stale result instead of overwriting the save.
  const pendingVisibilityLoads = new Map<string, Promise<void>>();
  const visibilityGeneration = new Map<string, number>();
  function visibilityGenerationFor(connectionId: string): number {
    return visibilityGeneration.get(connectionId) ?? 0;
  }

  // Concurrent callers share one flight and all await its result (the Filters dialog seeds its
  // draft from it).
  function loadVisibility(connectionId: string): Promise<void> {
    if (treeState.visibility[connectionId]) return Promise.resolve();
    const pending = pendingVisibilityLoads.get(connectionId);
    if (pending) return pending;
    const generation = visibilityGenerationFor(connectionId);
    const flight = (async () => {
      try {
        const result = await control.filtersList(connectionId);
        if (visibilityGenerationFor(connectionId) !== generation) return;
        treeState.visibility[connectionId] = result;
      } finally {
        pendingVisibilityLoads.delete(connectionId);
      }
    })();
    pendingVisibilityLoads.set(connectionId, flight);
    return flight;
  }

  async function saveVisibility(connectionId: string, visibility: TreeVisibility): Promise<void> {
    visibilityGeneration.set(connectionId, visibilityGenerationFor(connectionId) + 1);
    treeState.visibility[connectionId] = await control.filtersReplace(connectionId, visibility);
  }

  // Skips the round trip when `treeState.children[k]` is populated. The tree's copy is invalidated by
  // `onConnectionMetadataInvalidated` -> `refreshExpanded` (`refresh: true`) and an explicit refresh;
  // a collapse never discards it. Bumped by `collapse()` for the same key: `expand()` captures it
  // before its awaits and re-checks before `expanded.add(k)`, so a collapse during a pending connect sticks.
  const collapseSignal = new Map<string, number>();
  function collapseSignalFor(k: string): number {
    return collapseSignal.get(k) ?? 0;
  }

  async function expand(connectionId: string, path: string): Promise<void> {
    const k = rowKey(connectionId, path);
    if (treeState.loading.has(k)) return;
    const intent = collapseSignalFor(k);
    // Expanding a disconnected connection's node connects it first, rather than surfacing
    // E_DISCONNECTED — the twisty is the primary way users browse, so it shouldn't require a
    // separate explicit Connect click first.
    try {
      if (useConnectionsStore().states[connectionId]?.status !== 'connected') {
        treeState.loading.add(k);
        try {
          await useConnectionsStore().connectConnection(connectionId);
        } finally {
          treeState.loading.delete(k);
        }
      }
      if (useConnectionsStore().states[connectionId]?.status !== 'connected') return;
      await loadVisibility(connectionId);
    } catch (err) {
      reportError(connectionId, path, err);
      return;
    }
    if (collapseSignalFor(k) !== intent) return;
    treeState.expanded.add(k);
    if (treeState.children[k]) return;
    await loadChildren(connectionId, path, false);
  }

  // A failed tree action (expand, menu item) shows on its row through the same ErrorPopover a
  // failed children load uses.
  function reportError(connectionId: string, path: string, err: unknown): void {
    treeState.errors[rowKey(connectionId, path)] = errorText(err);
  }

  function collapse(connectionId: string, path: string): void {
    const k = rowKey(connectionId, path);
    collapseSignal.set(k, collapseSignalFor(k) + 1);
    treeState.expanded.delete(k);
  }

  // A group row is a view over its parent's fetched children with no adapter path: toggling flips
  // `treeState.expanded` directly, since expand()/collapse() would connect and issue an IPC call for a
  // synthetic path.
  function toggleGroup(connectionId: string, path: string): void {
    const k = rowKey(connectionId, path);
    if (treeState.expanded.has(k)) treeState.expanded.delete(k);
    else treeState.expanded.add(k);
  }

  // refresh = drop the row's whole cached entry, then read again. `treeInvalidate` drops all four
  // kinds sharing the row (`refresh:true` replaced only 'children', leaving others stale);
  // `dropSchemaColumns` clears the console-facing copy. A disconnect during the invalidate await
  // bumps the epoch; both refreshers bail when it moved, or `loadChildren` would write children for
  // a dropped connection.
  async function refresh(connectionId: string, path: string): Promise<void> {
    const epoch = connectionEpochFor(connectionId);
    treeState.expanded.add(rowKey(connectionId, path));
    await control.treeInvalidate(connectionId, path);
    if (connectionEpochFor(connectionId) !== epoch) return;
    useSchemaColumnsStore().dropSchemaColumns(connectionId, path);
    await loadChildren(connectionId, path, false);
  }

  // A connection row's Refresh and *Refresh all*: drops every row for the connection, then re-reads
  // exactly the expanded set, the same lazy re-fetch a reconnect's invalidation produces.
  async function refreshConnection(connectionId: string): Promise<void> {
    const epoch = connectionEpochFor(connectionId);
    await control.treeInvalidate(connectionId);
    if (connectionEpochFor(connectionId) !== epoch) return;
    useSchemaColumnsStore().dropSchemaColumns(connectionId);
    await refreshExpanded(connectionId);
  }

  // Re-fetches every expanded path breadth-first and sequentially, never N parallel engine calls on
  // one client. An expanded group's synthetic '#'-path is skipped: no adapter path, covered by its
  // real parent. `refresh:false`: each row is already invalidated or stale under the new epoch, and
  // `true` would refetch a path a sibling window may have refreshed.
  async function refreshExpanded(connectionId: string): Promise<void> {
    const prefix = `${connectionId}|`;
    const paths = [...treeState.expanded]
      .filter((k) => k.startsWith(prefix))
      .map((k) => k.slice(prefix.length))
      .filter((path) => !path.includes('#'))
      .sort((a, b) => a.split('/').length - b.split('/').length);
    for (const path of paths) {
      await loadChildren(connectionId, path, false);
    }
  }

  // A leaf's Refresh (relation, Mongo collection): drops the object's whole row and reloads any open tab on
  // it, instead of calling Children on a path every adapter answers with []. No tree call for the leaf; the
  // next data/definition tab open re-runs describe/definition, and no op-log row is written.
  async function refreshObject(connectionId: string, path: string): Promise<void> {
    await control.treeInvalidate(connectionId, path);
    reloadTabsForTarget(connectionId, path, '');
  }

  function collapseAll(): void {
    treeState.expanded.clear();
  }

  // "Reveal in project panel": expands every ancestor sequentially, selects the row, scrolls it into
  // view. A keyBrowser database/bucket is a leaf, so a path into one truncates at that container.
  async function revealPath(connectionId: string, path: string): Promise<void> {
    if (!treeState.expanded.has(rowKey(connectionId, ''))) {
      await expand(connectionId, '');
    }
    const keyBrowser = useConnectionsStore().states[connectionId]?.caps?.keyBrowser === true;
    const segments = path.split('/').filter(Boolean);
    let ancestor = '';
    for (let i = 0; i < segments.length - 1; i++) {
      ancestor = ancestor ? `${ancestor}/${segments[i]}` : segments[i];
      const kind = pathTail(ancestor)?.kind;
      if (keyBrowser && (kind === 'database' || kind === 'bucket')) {
        const key = rowKey(connectionId, ancestor);
        treeState.selected = key;
        treeState.pendingScrollKey = key;
        return;
      }
      if (!treeState.expanded.has(rowKey(connectionId, ancestor))) {
        await expand(connectionId, ancestor);
      }
    }
    // A Postgres partition's path sits beside its parent, not under it, so its row may not render.
    const lastAncestor = rowKey(connectionId, ancestor);
    const rendered = treeState.children[lastAncestor]?.some((n) => n.path === path);
    const key = rendered === false ? lastAncestor : rowKey(connectionId, path);
    treeState.selected = key;
    treeState.pendingScrollKey = key;
  }

  async function refreshAllConnections(): Promise<void> {
    for (const conn of useConnectionsStore().records) {
      await refreshConnection(conn.id);
    }
  }

  // Purges every collection keyed by connection identity. Driven off onConnectionsChanged, not
  // deleteConnection(), so every deletion path (menu, direct IPC, bulk) is covered.
  function dropConnectionState(connectionId: string): void {
    connectionEpoch.set(connectionId, connectionEpochFor(connectionId) + 1);
    const prefix = `${connectionId}|`;
    for (const k of Object.keys(treeState.children)) {
      if (k.startsWith(prefix)) delete treeState.children[k];
    }
    for (const k of [...treeState.expanded]) {
      if (k.startsWith(prefix)) treeState.expanded.delete(k);
    }
    for (const k of [...treeState.loading]) {
      if (k.startsWith(prefix)) treeState.loading.delete(k);
    }
    for (const k of Object.keys(treeState.errors)) {
      if (k.startsWith(prefix)) delete treeState.errors[k];
    }
    delete treeState.visibility[connectionId];
    for (const k of Object.keys(treeState.savedQueries)) {
      if (k.startsWith(prefix)) delete treeState.savedQueries[k];
    }
    if (treeState.selected?.startsWith(prefix)) treeState.selected = null;
    if (treeState.pendingScrollKey?.startsWith(prefix)) treeState.pendingScrollKey = null;
  }

  // Every connection id this module holds state for. Exported only for the Playwright
  // `window.__kiraTreeConnectionIds` hook.
  function knownConnectionIds(): Set<string> {
    const ids = new Set<string>();
    const addFromKey = (k: string): void => {
      const i = k.indexOf('|');
      ids.add(i >= 0 ? k.slice(0, i) : k);
    };
    for (const k of Object.keys(treeState.children)) addFromKey(k);
    for (const k of treeState.expanded) addFromKey(k);
    for (const k of treeState.loading) addFromKey(k);
    for (const k of Object.keys(treeState.errors)) addFromKey(k);
    for (const k of Object.keys(treeState.visibility)) addFromKey(k);
    for (const k of Object.keys(treeState.savedQueries)) addFromKey(k);
    return ids;
  }

  let unsubscribeInvalidated: (() => void) | null = null;
  let unsubscribeConnectionsChanged: (() => void) | null = null;
  let unsubscribeConnectionState: (() => void) | null = null;
  let unsubscribeFilters: (() => void) | null = null;

  function initTreeSync(): void {
    unsubscribeInvalidated?.();
    unsubscribeInvalidated = control.onConnectionMetadataInvalidated((connectionId) => {
      void refreshExpanded(connectionId);
    });

    // A filters edit in the connection's file: take the new visibility and reload what is open.
    unsubscribeFilters?.();
    unsubscribeFilters = control.onConnectionFiltersChanged(({ connectionId, visibility }) => {
      visibilityGeneration.set(connectionId, visibilityGenerationFor(connectionId) + 1);
      treeState.visibility[connectionId] = visibility;
      void refreshExpanded(connectionId);
    });

    unsubscribeConnectionsChanged?.();
    unsubscribeConnectionsChanged = control.onConnectionsChanged((records) => {
      const liveIds = new Set(records.map((r) => r.id));
      for (const id of knownConnectionIds()) {
        if (!liveIds.has(id)) dropConnectionState(id);
      }
    });

    // A disconnected connection's tree copy is not authoritative (L1 metadata is persisted server-side
    // and refreshed on reconnect), so release it like a deleted one's. Driven off `onConnectionState`,
    // not `disconnectConnection()`, to cover a lost connection too. `connecting`/`error` are left
    // alone: collapsing on a transient state would refetch a still-expanded tree.
    unsubscribeConnectionState?.();
    unsubscribeConnectionState = control.onConnectionState((state) => {
      if (state.status === 'disconnected') dropConnectionState(state.connectionId);
    });
  }

  // One TreeNode's row plus its expanded subtree, shared by ungrouped nodes and group members (one depth
  // deeper, never a second grouping pass). Returns whether this node or anything under it matched the query.
  function buildNodeRow(
    connectionId: string,
    node: TreeNode,
    depth: number,
    view: ConnectionView,
    query: string,
    out: TreeRowVm[],
    stats: SearchStats,
  ): boolean {
    const k = rowKey(connectionId, node.path);
    const selfMatches = query ? matchesQuery(node.name, query) : false;
    // A view/matview is a leaf whatever a cached `hasChildren` says (an older L1 payload can still
    // carry `true`). A table expands only when `hasChildren` says so (partitions). A keyBrowser
    // database/bucket is a leaf too.
    const leaf = isLeafNode(node, view.keyBrowser);
    const childNodes = leaf ? undefined : treeState.children[k];
    const naturallyExpanded = !leaf && treeState.expanded.has(k);

    if (query && node.hasChildren && !leaf && !childNodes) stats.incomplete = true;

    const childOut: TreeRowVm[] = [];
    let descendantMatch = false;
    // Search looks inside anything already cached regardless of expansion; it never triggers a fetch.
    if (childNodes && (query ? true : naturallyExpanded)) {
      descendantMatch = buildRows(
        connectionId,
        node.path,
        childNodes,
        depth + 1,
        view,
        query,
        childOut,
        stats,
      );
    }

    if (query && !selfMatches && !descendantMatch) return false;

    const rowExpanded = query ? naturallyExpanded || descendantMatch : naturallyExpanded;
    out.push({
      key: k,
      depth,
      connectionId,
      path: node.path,
      kind: node.kind,
      name: node.name,
      hasChildren: leaf ? false : node.hasChildren,
      detail: node.detail,
      badges: node.badges,
      expanded: rowExpanded,
      loading: treeState.loading.has(k),
      error: treeState.errors[k],
      matched: query ? selfMatches : undefined,
    });
    // `push(...arr)` spreads into the argument list, which engines cap around 65k-125k and then throw
    // RangeError; searchResult accumulates across every connection, so this is a hard failure.
    if (rowExpanded) for (const r of childOut) out.push(r);
    return selfMatches || descendantMatch;
  }

  // Split out of buildRows to keep biome's cognitive-complexity score under the ceiling: one group
  // folder's row plus its members, appended to `out` when it or a member matches. Returns whether the
  // group matched.
  function buildGroupRow(
    connectionId: string,
    parentPath: string,
    group: { kind: NodeKind; nodes: TreeNode[] },
    depth: number,
    view: ConnectionView,
    query: string,
    out: TreeRowVm[],
    stats: SearchStats,
  ): boolean {
    const path = groupPath(parentPath, group.kind);
    const k = rowKey(connectionId, path);
    const childOut: TreeRowVm[] = [];
    let anyChildMatch = false;
    for (const member of group.nodes) {
      if (buildNodeRow(connectionId, member, depth + 1, view, query, childOut, stats)) {
        anyChildMatch = true;
      }
    }
    if (query && !anyChildMatch) return false;

    const connectionKind = useConnectionsStore().connectionRecord(connectionId)?.kind;
    const naturallyExpanded = treeState.expanded.has(k);
    const rowExpanded = query ? naturallyExpanded || anyChildMatch : naturallyExpanded;
    out.push({
      key: k,
      depth,
      connectionId,
      path,
      kind: 'group',
      groupKind: group.kind,
      name: connectionKind ? labelForGroup(group.kind, connectionKind) : group.kind,
      hasChildren: true,
      expanded: rowExpanded,
      loading: false,
    });
    if (rowExpanded) for (const r of childOut) out.push(r);
    return anyChildMatch;
  }

  function buildRows(
    connectionId: string,
    parentPath: string,
    nodes: TreeNode[],
    depth: number,
    view: ConnectionView,
    query: string,
    out: TreeRowVm[],
    stats: SearchStats,
  ): boolean {
    let anyMatch = false;
    const visible = nodes.filter((node) => isVisible(node, view.sets));
    const { ungrouped, groups } = partitionChildren(visible);

    for (const node of ungrouped) {
      if (buildNodeRow(connectionId, node, depth, view, query, out, stats)) anyMatch = true;
    }

    for (const group of groups) {
      if (buildGroupRow(connectionId, parentPath, group, depth, view, query, out, stats)) {
        anyMatch = true;
      }
    }
    return anyMatch;
  }

  // `buildRows`/`buildNodeRow` recurse over every cached node: thousands per keystroke if driven by
  // `treeState.search`, which the inputs write directly. `debouncedQuery` updates after typing settles
  // (`TIMING.search`); `searchResult` and TreeRow.vue's highlight read it. Trim/lowercase live in
  // `activeSearchQuery`.
  const debouncedQuery = refDebounced(
    computed(() => treeState.search),
    TIMING.search,
  );

  // TreeRow.vue's highlightParts() needs the exact query that produced row.matched, not the live
  // (undebounced) treeState.search — otherwise the highlighted substring can briefly disagree with
  // why a row is even showing as matched.
  const activeSearchQuery = computed(() => debouncedQuery.value.trim().toLowerCase());

  // One connection's row plus its (search-filtered) expanded children. Every reactive read must run
  // inside `searchResult`'s dependency tracking: never hoist or memoize this separately. `null` means
  // filtered out entirely.
  function connectionRow(
    conn: ConnectionSummary,
    query: string,
    stats: SearchStats,
  ): { row: TreeRowVm; children: readonly TreeRowVm[] } | null {
    const connKey = rowKey(conn.id, '');
    const state = useConnectionsStore().states[conn.id];
    const naturallyExpanded = treeState.expanded.has(connKey);
    const childNodes = treeState.children[connKey];
    const view: ConnectionView = {
      sets: toSets(treeState.visibility[conn.id] ?? EMPTY_VISIBILITY),
      keyBrowser: state?.caps?.keyBrowser === true,
    };

    if (query && !childNodes) stats.incomplete = true;

    const childOut: TreeRowVm[] = [];
    let descendantMatch = false;
    if (childNodes && (query ? true : naturallyExpanded)) {
      descendantMatch = buildRows(conn.id, '', childNodes, 1, view, query, childOut, stats);
    }

    const selfMatches = query ? matchesQuery(conn.name, query) : false;
    if (query && !selfMatches && !descendantMatch) return null;

    const rowExpanded = query ? naturallyExpanded || descendantMatch : naturallyExpanded;
    const status = state?.status ?? 'disconnected';
    const row: TreeRowVm = {
      key: connKey,
      depth: 0,
      connectionId: conn.id,
      path: '',
      kind: 'connection',
      name: conn.name,
      hasChildren: true,
      expanded: rowExpanded,
      loading: treeState.loading.has(connKey),
      error: treeState.errors[connKey],
      matched: query ? selfMatches : undefined,
      color: conn.color,
      status,
      statusDetail: status === 'error' ? (state?.error ?? null) : (state?.serverVersion ?? null),
    };
    return { row, children: rowExpanded ? childOut : [] };
  }

  const searchResult = computed(() => {
    const rows: TreeRowVm[] = [];
    const stats: SearchStats = { incomplete: false };
    const query = activeSearchQuery.value;

    for (const conn of useConnectionsStore().records) {
      const result = connectionRow(conn, query, stats);
      if (!result) continue;
      rows.push(result.row);
      for (const r of result.children) rows.push(r);
    }

    return { rows, incomplete: query ? stats.incomplete : false };
  });

  const visibleRows = computed<TreeRowVm[]>(() => searchResult.value.rows);
  const searchIncomplete = computed<boolean>(() => searchResult.value.incomplete);

  return {
    ...toRefs(treeState),
    selectRow,
    loadSavedQueries,
    loadVisibility,
    saveVisibility,
    reportError,
    expand,
    collapse,
    toggleGroup,
    refresh,
    refreshConnection,
    refreshObject,
    collapseAll,
    revealPath,
    refreshAllConnections,
    knownConnectionIds,
    initTreeSync,
    activeSearchQuery,
    visibleRows,
    searchIncomplete,
  };
});
