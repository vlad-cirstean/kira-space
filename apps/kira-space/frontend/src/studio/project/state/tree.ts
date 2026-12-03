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

// `sets` (the checkbox filter) and `keyBrowser` (whether database/bucket rows are leaves here) are
// both per-connection facts computed once in searchResult below and threaded through unchanged —
// bundled together rather than as a further positional parameter, since buildRows/buildNodeRow
// already took six/seven of those each.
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
  //
  // `children` is a nested shallowReactive. `treeState` stays a deep reactive() because expanded/loading
  // are Sets mutated in place, but the only writers of `children` (`loadChildren`, `dropConnectionState`)
  // replace or delete whole entries. A big schema or Redis namespace caches thousands of TreeNodes, and
  // deep-wrapping each bought nothing. reactive() returns an already-reactive nested value as is, so
  // nesting a shallowReactive does not double-proxy.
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
      // `result.truncated` is deliberately unread here — no level the project tree
      // ever renders can truncate (every SQL/Mongo/Kafka/SQS catalog enumerates a bounded
      // set in one round trip, and Redis/S3 stop expanding at the database/bucket). Only
      // views/browse/state.ts's own levels can, and it's the only place that shows the strip.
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

  // Skips the round trip when `treeState.children[k]` is populated: that returns data the renderer already
  // holds and renders. The tree's copy has two invalidation sources, both still running:
  // `onConnectionMetadataInvalidated` -> `refreshExpanded` (passes `refresh: true`, bypassing this return)
  // and an explicit context-menu refresh. A collapse never discards it, so re-expanding is a pure re-render.
  // Bumped by `collapse()` for the same row key: `expand()` captures it before its connect/`loadVisibility`
  // awaits and re-checks before `expanded.add(k)`. A collapse landing during a pending connect must stick,
  // not be undone when connect resolves.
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

  // A group row is a pure view over its parent's already-fetched children — there is no
  // adapter path for it, so toggling flips treeState.expanded directly rather than going through
  // expand()/collapse(), which would connect the connection and issue an IPC call for a synthetic
  // path no adapter has ever heard of.
  function toggleGroup(connectionId: string, path: string): void {
    const k = rowKey(connectionId, path);
    if (treeState.expanded.has(k)) treeState.expanded.delete(k);
    else treeState.expanded.add(k);
  }

  // refresh = drop the row's whole cached entry, then read again (container, connection root, and a group's
  // Refresh, which targets its parent path). `treeInvalidate` drops all four kinds sharing the row (a plain
  // `refresh:true` replaced only 'children', leaving describe/definition/columns stale); `dropSchemaColumns`
  // clears the console-facing 'columns' copy; `loadChildren`'s `refresh:false` is then a guaranteed miss.
  // A disconnect during the invalidate await drops the connection's state and bumps the epoch; `loadChildren`
  // would capture the new epoch and write children for a dropped connection, so both refreshers bail when it moved.
  async function refresh(connectionId: string, path: string): Promise<void> {
    const epoch = connectionEpochFor(connectionId);
    treeState.expanded.add(rowKey(connectionId, path));
    await control.treeInvalidate(connectionId, path);
    if (connectionEpochFor(connectionId) !== epoch) return;
    useSchemaColumnsStore().dropSchemaColumns(connectionId, path);
    await loadChildren(connectionId, path, false);
  }

  // A connection row's own Refresh, and *Refresh all* (via refreshAllConnections below): drops
  // every row for the whole connection (the `path` omitted), then re-reads exactly the
  // expanded set — the same lazy, per-path re-fetch a reconnect's invalidation push already
  // produces, so this and a reconnect never disagree about what "refreshed" means.
  async function refreshConnection(connectionId: string): Promise<void> {
    const epoch = connectionEpochFor(connectionId);
    await control.treeInvalidate(connectionId);
    if (connectionEpochFor(connectionId) !== epoch) return;
    useSchemaColumnsStore().dropSchemaColumns(connectionId);
    await refreshExpanded(connectionId);
  }

  // Re-fetches every expanded path for the reconnected connection, breadth-first and sequentially, never N
  // parallel engine calls on one client. An expanded group's synthetic '#'-path is skipped: it has no adapter
  // path, its members are covered by its real parent, and `treeChildren` would decode a bogus node name.
  //
  // `refresh:false`, not true: each row is already freshly invalidated (`refreshConnection`) or stale under
  // the new epoch (`tree.Service` freshness rule), so it reaches the server; `refresh:true` would refetch a
  // path a sibling window may have refreshed under the same epoch.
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

  // "Reveal in project panel": expands every ancestor in order, sequentially as `refreshExpanded`, then
  // selects the row and asks the tree view to scroll it into view.
  //
  // A keyBrowser connection's database/bucket is a leaf: nothing beneath it has a tree row, so a path
  // reaching into one truncates at that container, and the deepest rendered ancestor is selected/scrolled.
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

  // Purges every collection this module keys by connection identity. Driven off
  // onConnectionsChanged (below) rather than off deleteConnection() directly, so every deletion
  // path is covered — the context menu, a direct IPC call, a future bulk delete — the same
  // reasoning state/connections.ts:44-50 records for that channel.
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

  // Every connection id this module holds state for, from the six collections' keys (`visibility` by
  // connectionId, the rest by rowKey). Exported only for the Playwright `window.__kiraTreeConnectionIds` hook.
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

    // A disconnected connection's tree copy is neither authoritative nor reused (L1 metadata is persisted
    // server-side and refreshed on every reconnect, docs/ARCHITECTURE.md Caching), so release it as a
    // deleted connection's is (`dropConnectionState`), on a different signal. Driven off control's
    // `onConnectionState` broadcast, not `disconnectConnection()`, so it covers every path (Disconnect
    // click, main reporting a lost connection). `connecting`/`error` are left alone: a transient or
    // retriable state would otherwise collapse and re-fetch a still-expanded tree.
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
    // A view/matview is a leaf whatever a cached node's `hasChildren` says: an L1 payload cached before
    // columns moved to the definition view can still carry `hasChildren: true` until the next reconnect.
    // A table expands only when `hasChildren` says so (partitions). Database/bucket of a keyBrowser
    // connection are leaves too.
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
    // Array.prototype.push(...arr) spreads into the argument list — engines cap
    // that in the ~65k-125k range and throw RangeError past it. searchResult accumulates across
    // every connection and expanded level, so this is a hard failure on a large enough expansion,
    // not a slow path.
    if (rowExpanded) for (const r of childOut) out.push(r);
    return selfMatches || descendantMatch;
  }

  // Split out of buildRows (nesting one level deeper inside the store body pushed biome's
  // cognitive-complexity score over the ceiling with zero logic change) — one group folder's
  // own row plus its members, appended to `out` when it (or a member) matches. Returns whether this
  // group matched, the same contract buildRows' own inlined loop body had.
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

  // `buildRows`/`buildNodeRow` recurse over every cached node of every connection: thousands of nodes per
  // keystroke if driven by `treeState.search`, which SearchBox.vue/ProjectPanel.vue write directly (so the
  // input stays responsive). `debouncedQuery` updates only after typing settles (`TIMING.search`) and
  // `searchResult` plus TreeRow.vue's highlight (via `activeSearchQuery`) read it: one recompute per pause.
  // `refDebounced` replaces a hand-rolled watch+setTimeout; trim/lowercase live in `activeSearchQuery`.
  const debouncedQuery = refDebounced(
    computed(() => treeState.search),
    TIMING.search,
  );

  // TreeRow.vue's highlightParts() needs the exact query that produced row.matched, not the live
  // (undebounced) treeState.search — otherwise the highlighted substring can briefly disagree with
  // why a row is even showing as matched.
  const activeSearchQuery = computed(() => debouncedQuery.value.trim().toLowerCase());

  // One connection's row plus its (possibly search-filtered) expanded children. Every reactive read inside
  // must run inside `searchResult`'s dependency tracking, so `searchResult` calls this synchronously from
  // its computed callback; never hoist or memoize it separately. `null` means filtered out entirely
  // (the query matched neither its name nor anything under it).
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
