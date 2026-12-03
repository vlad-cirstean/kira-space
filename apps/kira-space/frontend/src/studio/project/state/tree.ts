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
  /** Group rows only: the NodeKind this folder collects, for the icon and empty check. */
  groupKind?: NodeKind;
  name: string;
  hasChildren: boolean;
  detail?: string;
  badges?: string[];
  expanded: boolean;
  loading: boolean;
  error?: string;
  matched?: boolean;
  color?: ConnectionColor;
  status?: ConnectionStatus;
  statusDetail?: string | null;
}

// `database:kira_test/schema:app#function`: a real encoded path never contains '#'
// (`encodeURIComponent('#')` is '%23'), so this collides with no node or group path.
function groupPath(parentPath: string, kind: NodeKind): string {
  return `${parentPath}#${kind}`;
}

// The parent path a group's own Refresh/menu actions target; inverse of groupPath().
export function groupParentPath(path: string): string {
  return path.slice(0, path.lastIndexOf('#'));
}

// Pure and at module scope so non-store callers (schemaColumns.ts, filterTree.ts, completion.ts,
// specs) format a key without a store instance.
export function rowKey(connectionId: string, path: string): string {
  return `${connectionId}|${path}`;
}

interface SearchStats {
  incomplete: boolean;
}

// `sets` (checkbox filter) and `keyBrowser` (database/bucket rows are leaves) are per-connection
// facts computed once in searchResult, bundled to keep buildRows/buildNodeRow at one parameter.
interface ConnectionView {
  sets: VisibilitySets;
  keyBrowser: boolean;
}

// Separate from the tree's browsing/caching state: the "Saved filters" dialog's
// open/connectionId/focusPath, like `useSchemaDialogStore`.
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
  // key: `${connectionId}|${encodedPath}`; '' is the connection root. `children` is a nested
  // shallowReactive: entries are replaced whole, so deep wrapping gains nothing.
  const treeState = reactive({
    children: shallowReactive({} as Record<string, TreeNode[]>),
    expanded: new Set<string>(),
    loading: new Set<string>(),
    errors: {} as Record<string, string>,
    visibility: {} as Record<string, TreeVisibility>,
    search: '',
    selected: null as string | null,
    /** Set by revealPath(); ProjectTree.vue scrolls the row into view. */
    pendingScrollKey: null as string | null,
    savedQueries: {} as Record<string, SavedFilterQuery[]>,
  });

  function selectRow(key: string): void {
    treeState.selected = key;
  }

  // Fetched right before opening a relation's context menu, never memoised: a saved filter can
  // change between right-clicks, and the IPC is fast.
  async function loadSavedQueries(connectionId: string, path: string): Promise<void> {
    treeState.savedQueries[rowKey(connectionId, path)] = await control.queriesList(
      connectionId,
      path,
    );
  }

  // Connection-scoped epoch bumped by `dropConnectionState`: a load in flight at disconnect or
  // delete must not write back after the drop.
  const connectionEpoch = new Map<string, number>();
  function connectionEpochFor(connectionId: string): number {
    return connectionEpoch.get(connectionId) ?? 0;
  }

  // Per-key request token: only the latest call may write children/errors or clear the spinner, so
  // an older overlapping load cannot win.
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
      // `result.truncated` is unread on purpose: no level the project tree renders can truncate;
      // only views/browse/state.ts levels can, and it shows the strip.
      treeState.children[k] = result.nodes;
    } catch (err) {
      if (connectionEpochFor(connectionId) !== epoch || !isLatestLoadToken(k, token)) return;
      treeState.errors[k] = errorText(err);
    } finally {
      if (isLatestLoadToken(k, token)) treeState.loading.delete(k);
    }
  }

  // Single-flight (a presence check let two concurrent `expand()`s both issue `filtersList`) and
  // generation-guarded: `saveVisibility` bumps `visibilityGeneration`, discarding a stale in-flight
  // result.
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

  // Skips the round trip when `treeState.children[k]` is populated; invalidated by metadata
  // invalidation and refresh, never collapse. `expand()` re-checks the collapse token before
  // `expanded.add(k)`, so a collapse during a pending connect sticks.
  const collapseSignal = new Map<string, number>();
  function collapseSignalFor(k: string): number {
    return collapseSignal.get(k) ?? 0;
  }

  async function expand(connectionId: string, path: string): Promise<void> {
    const k = rowKey(connectionId, path);
    if (treeState.loading.has(k)) return;
    const intent = collapseSignalFor(k);
    // Expanding a disconnected connection's node connects it first instead of surfacing
    // E_DISCONNECTED: the twisty is the main way to browse.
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

  // A failed tree action shows on its row through the same ErrorPopover a failed children load
  // uses.
  function reportError(connectionId: string, path: string, err: unknown): void {
    treeState.errors[rowKey(connectionId, path)] = errorText(err);
  }

  function collapse(connectionId: string, path: string): void {
    const k = rowKey(connectionId, path);
    collapseSignal.set(k, collapseSignalFor(k) + 1);
    treeState.expanded.delete(k);
  }

  // A group row views its parent's fetched children with no adapter path: toggling flips
  // `treeState.expanded` directly, since expand()/collapse() would connect for a synthetic path.
  function toggleGroup(connectionId: string, path: string): void {
    const k = rowKey(connectionId, path);
    if (treeState.expanded.has(k)) treeState.expanded.delete(k);
    else treeState.expanded.add(k);
  }

  // Refresh drops the row's whole cached entry, then re-reads: `treeInvalidate` drops all four
  // kinds sharing the row, `dropSchemaColumns` the console copy. Both refreshers bail when a
  // disconnect bumped the epoch, else `loadChildren` writes for a dropped connection.
  async function refresh(connectionId: string, path: string): Promise<void> {
    const epoch = connectionEpochFor(connectionId);
    treeState.expanded.add(rowKey(connectionId, path));
    await control.treeInvalidate(connectionId, path);
    if (connectionEpochFor(connectionId) !== epoch) return;
    useSchemaColumnsStore().dropSchemaColumns(connectionId, path);
    await loadChildren(connectionId, path, false);
  }

  // A connection row's Refresh and *Refresh all*: drops every row for the connection, then re-reads
  // exactly the expanded set, as a reconnect's invalidation does.
  async function refreshConnection(connectionId: string): Promise<void> {
    const epoch = connectionEpochFor(connectionId);
    await control.treeInvalidate(connectionId);
    if (connectionEpochFor(connectionId) !== epoch) return;
    useSchemaColumnsStore().dropSchemaColumns(connectionId);
    await refreshExpanded(connectionId);
  }

  // Re-fetches every expanded path breadth-first and sequentially, never N parallel calls on one
  // client; an expanded group's synthetic '#'-path is skipped. `refresh:false`: rows are already
  // invalidated, and `true` would refetch what a sibling window refreshed.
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

  // A leaf's Refresh drops the object's row and reloads any open tab on it; no tree call (adapters
  // answer Children on a leaf with []) and no op-log row.
  async function refreshObject(connectionId: string, path: string): Promise<void> {
    await control.treeInvalidate(connectionId, path);
    reloadTabsForTarget(connectionId, path, '');
  }

  function collapseAll(): void {
    treeState.expanded.clear();
  }

  // "Reveal in project panel": expands every ancestor sequentially, selects and scrolls to the row;
  // a keyBrowser database/bucket is a leaf, so the path truncates there.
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

  // Every connection id this module holds state for; exported only for the Playwright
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

    // A disconnected connection's tree copy is not authoritative: release it like a deleted one's.
    // Driven off `onConnectionState`; `connecting`/`error` stay, since collapsing on a transient
    // state would refetch.
    unsubscribeConnectionState?.();
    unsubscribeConnectionState = control.onConnectionState((state) => {
      if (state.status === 'disconnected') dropConnectionState(state.connectionId);
    });
  }

  // One TreeNode's row plus its expanded subtree, shared by ungrouped nodes and group members.
  // Returns whether it or anything under it matched.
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
    // A view/matview is a leaf whatever a cached `hasChildren` says (older payloads may carry
    // `true`); a table expands only when `hasChildren` says so.
    const leaf = isLeafNode(node, view.keyBrowser);
    const childNodes = leaf ? undefined : treeState.children[k];
    const naturallyExpanded = !leaf && treeState.expanded.has(k);

    if (query && node.hasChildren && !leaf && !childNodes) stats.incomplete = true;

    const childOut: TreeRowVm[] = [];
    let descendantMatch = false;
    // Search looks inside anything cached regardless of expansion; it never triggers a fetch.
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
    // `push(...arr)` spreads into the argument list, which engines cap around 65k-125k
    // (RangeError); searchResult accumulates across every connection, so this is a hard failure.
    if (rowExpanded) for (const r of childOut) out.push(r);
    return selfMatches || descendantMatch;
  }

  // Split out of buildRows for biome's cognitive-complexity ceiling: one group folder's row plus
  // members, appended when it or a member matches.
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

  // `buildRows`/`buildNodeRow` recurse over every cached node, thousands per keystroke if driven by
  // `treeState.search`; `debouncedQuery` updates after typing settles (`TIMING.search`).
  const debouncedQuery = refDebounced(
    computed(() => treeState.search),
    TIMING.search,
  );

  // TreeRow.vue's highlightParts() needs the exact query behind row.matched, not the live
  // `treeState.search`, or the highlight can disagree with why the row matched.
  const activeSearchQuery = computed(() => debouncedQuery.value.trim().toLowerCase());

  // One connection's row plus its search-filtered expanded children. Every reactive read must stay
  // inside `searchResult`'s dependency tracking: never hoist or memoize.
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
