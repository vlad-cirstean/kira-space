import type { PageSize } from '@shared/domain/tabs';
import { pathParent, type TreeNode } from '@shared/domain/tree';
import { defineStore } from 'pinia';
import { markRaw } from 'vue';
import { pinia } from '../../../state/pinia';
import { useTabsStore } from '../../../state/tabs';
import { control } from '../../bridge/control';
import { useStaleDataStore } from '../../state/staleData';
import { registerBrowseInvalidate, registerTabReload } from '../../state/viewCommands';
import { classifyLoadError, createRuntimeStore } from '../shared/viewOp';

// One level at a time, loaded by a single `treeChildren` call, never a second tree. `nodes` is exactly what `children(level)` returned; nothing to page,
// and `kira:tree:children` is not a cancellable engine op.
interface BrowseViewRuntime {
  status: 'idle' | 'loading' | 'error';
  error: { code: string; message: string } | null;
  /** The last *action* (a key/object delete from this level) that failed, verbatim from the server; sibling to `error` (a failed *load*). Cleared by the next successful action or load. */
  actionError: string | null;
  nodes: TreeNode[];
  /** This level's listing stopped at the adapter's round budget: BrowseView.vue's strip is the only surface rendering these levels. Refresh is the only way to retry. */
  truncated: boolean;
  /** Substring filter over `nodes`, runtime-only — mirrors grid/state.ts's `searchOpen`. */
  filter: string;
  /** Filter bar visibility; kept here so a tab switch does not hide a still-active filter. */
  filterOpen: boolean;
  /** The row that holds the list's roving tab stop, by path. */
  selected: string | null;
  /** Monotonic per tab. `load()` captures it before its await and drops its result on all three exit paths if a newer load started: the supersession guard the other views keep as `opId`,
   * a counter here since `kira:tree:children` has no op id. */
  loadSeq: number;
  /** The split's value pane: the selected leaf's pager position, backing the `${tabId}::preview` KeyValueHost so KeyValuePane's pager has somewhere to read/write.
   * Reset to page 0 on every selection (`selectRow`); `previewPageSize` persists. */
  previewPageIndex: number;
  previewPageSize: PageSize;
  /** Redis key path to its TYPE, filled in windowed (BrowseView.vue's `@visible-range` calls ensureKeyTypes with on-screen paths), never the whole level (up to 200 000 keys).
   * `markRaw`'d like `nodes`; templates observe `keyTypesVersion`. Cleared on every level change (setLevel) so a path from the previous level never colours a row. */
  keyTypes: Map<string, string>;
  keyTypesVersion: number;
}

function defaultRuntime(): BrowseViewRuntime {
  return {
    status: 'idle',
    error: null,
    actionError: null,
    nodes: [],
    truncated: false,
    filter: '',
    filterOpen: false,
    selected: null,
    loadSeq: 0,
    previewPageIndex: 0,
    previewPageSize: 100,
    keyTypes: markRaw(new Map()),
    keyTypesVersion: 0,
  };
}

export const useBrowseViewStore = defineStore('browseView', () => {
  const { runtime, ensureRuntime, setActionError } = createRuntimeStore<BrowseViewRuntime>(
    defaultRuntime,
    {
      onClose: (tabId) => {
        delete pendingKeyTypePaths[tabId];
      },
    },
  );

  /** The level a tab is showing: `''` in session state means the tab's container path, so a fresh tab and one restored at its root agree. */
  function currentLevel(tabId: string): string | null {
    const tab = useTabsStore().findBrowseTab(tabId);
    if (!tab?.connectionId) return null;
    return tab.state.levelPath === '' ? tab.path : tab.state.levelPath;
  }

  async function load(tabId: string, opts?: { refresh?: boolean }): Promise<void> {
    const tab = useTabsStore().findBrowseTab(tabId);
    if (!tab?.connectionId) return;
    const level = currentLevel(tabId);
    if (level === null) return;
    const rt = ensureRuntime(tabId);
    const seq = ++rt.loadSeq;
    rt.status = 'loading';
    rt.error = null;
    rt.actionError = null;
    rt.truncated = false;
    try {
      const result = await control.treeChildren(tab.connectionId, level, opts?.refresh ?? false);
      if (rt.loadSeq !== seq) return; // superseded by a newer load
      // `runtime` is a deep reactive(), but a Redis/S3 level can hold up to 200 000 TreeNodes: a plain array would Proxy each for state nothing mutates in place
      // (`nodes` is replaced wholesale). Same markRaw precedent as project/state/tree.ts's `children`.
      rt.nodes = markRaw(result.nodes);
      rt.truncated = result.truncated;
      useStaleDataStore().stamp(tabId, tab.connectionId);
      rt.status = 'idle';
    } catch (err) {
      if (rt.loadSeq !== seq) return; // superseded by a newer load
      const failure = classifyLoadError(err);
      if (failure.kind === 'disconnected') {
        rt.status = 'idle';
        useTabsStore().unmarkHydrated(tabId);
        return;
      }
      rt.status = 'error';
      rt.error = { code: failure.code, message: failure.message };
      // levelPath has already advanced (setLevel patches it before load): leaving the previous level's nodes would attribute a listing to the wrong level,
      // and a row action (Delete) would target a node under the old level.
      rt.nodes = [];
    }
  }

  async function reload(tabId: string): Promise<void> {
    await load(tabId, { refresh: true });
  }

  // Normalizes `level` back to `''` when it equals the tab's own container path, so a tab that
  // descends and returns to its root looks identical (in session state) to one that never left it.
  async function setLevel(tabId: string, level: string): Promise<void> {
    const tab = useTabsStore().findBrowseTab(tabId);
    if (!tab) return;
    // A level change clears the previous level's `filter`/`selected`: a leftover substring filter
    // would silently hide the new level's children, and `selected` could point at another level's path.
    const rt = ensureRuntime(tabId);
    rt.filter = '';
    rt.selected = null;
    rt.previewPageIndex = 0;
    rt.keyTypes.clear();
    rt.keyTypesVersion++;
    pendingKeyTypePaths[tabId]?.clear();
    useTabsStore().patchBrowseTabState(tabId, { levelPath: level === tab.path ? '' : level });
    await load(tabId);
  }

  async function descend(tabId: string, path: string): Promise<void> {
    await setLevel(tabId, path);
  }

  /** Up — one level shallower. A no-op at the tab's own container (nothing shallower to show). */
  async function ascend(tabId: string): Promise<void> {
    const tab = useTabsStore().findBrowseTab(tabId);
    const level = currentLevel(tabId);
    if (!tab || level === null || level === tab.path) return;
    const parent = pathParent(level);
    if (parent === null) return;
    await setLevel(tabId, parent);
  }

  async function goToLevel(tabId: string, path: string): Promise<void> {
    await setLevel(tabId, path);
  }

  function setFilter(tabId: string, filter: string): void {
    const rt = runtime[tabId];
    if (rt) rt.filter = filter;
  }

  function setFilterOpen(tabId: string, open: boolean): void {
    ensureRuntime(tabId).filterOpen = open;
  }

  function selectRow(tabId: string, path: string | null): void {
    const rt = runtime[tabId];
    if (!rt) return;
    // A new selection previews a different value: its pager starts at page 0, like opening a fresh KeyValue tab.
    if (rt.selected !== path) rt.previewPageIndex = 0;
    rt.selected = path;
  }

  // Paths a treeKeyTypes call is in flight for, per tab: module-level, not runtime state, since it is only a dedupe guard. Cleared with `runtime` (createRuntimeStore's onClose) and on every level change.
  const pendingKeyTypePaths: Record<string, Set<string>> = {};

  // A defensive cap on ensureKeyTypes itself, not trusted to the caller, so a future caller cannot turn this into a whole-level fetch.
  const KEY_TYPES_BATCH_LIMIT = 200;

  // Fetches redis TYPE for `paths` not already known or in flight, batched and windowed by the caller. The in-flight set plus loadSeq guard is the interacting-rules case state.spec.ts covers.
  function ensureKeyTypes(tabId: string, paths: readonly string[]): void {
    const rt = runtime[tabId];
    if (!rt) return;
    if (!pendingKeyTypePaths[tabId]) pendingKeyTypePaths[tabId] = new Set();
    const pending = pendingKeyTypePaths[tabId];
    const need: string[] = [];
    for (const p of paths) {
      if (rt.keyTypes.has(p) || pending.has(p)) continue;
      need.push(p);
    }
    if (need.length === 0) return;
    const batch = need.slice(0, KEY_TYPES_BATCH_LIMIT);
    for (const p of batch) pending.add(p);
    // Tagged with the level's loadSeq (the supersession counter): a level change bumps it via load(), so a batch resolving after the user navigated away writes nothing.
    void loadKeyTypes(tabId, batch, rt.loadSeq, pending);
  }

  async function loadKeyTypes(
    tabId: string,
    batch: string[],
    seq: number,
    pending: Set<string>,
  ): Promise<void> {
    const tab = useTabsStore().findBrowseTab(tabId);
    if (!tab?.connectionId) {
      for (const p of batch) pending.delete(p);
      return;
    }
    try {
      const types = await control.treeKeyTypes(tab.connectionId, batch);
      for (const p of batch) pending.delete(p);
      const rt = runtime[tabId];
      if (!rt || rt.loadSeq !== seq) return; // superseded by a newer level load
      let wrote = false;
      for (let i = 0; i < batch.length; i++) {
        const t = types[i];
        const p = batch[i];
        if (t === undefined || p === undefined) continue;
        rt.keyTypes.set(p, t);
        wrote = true;
      }
      if (wrote) rt.keyTypesVersion++;
    } catch {
      // A failed batch is silent: rows keep the generic glyph, since a decorative badge must never raise the error strip a failed *listing* owns.
      for (const p of batch) pending.delete(p);
    }
  }

  // An upload/delete lands in a level the project tree no longer renders: this is how UploadObjectDialog.vue (and any future Browse-panel mutation) tells a live Browse tab its level may be stale, without project/ importing views/.
  async function invalidateLevel(connectionId: string, path: string): Promise<void> {
    for (const tabId of Object.keys(runtime)) {
      const tab = useTabsStore().findBrowseTab(tabId);
      if (!tab || tab.connectionId !== connectionId) continue;
      if (currentLevel(tabId) !== path) continue;
      await load(tabId, { refresh: true });
    }
  }

  /** Shown level is stale: connection gone, or listed under another connection session. */
  function isStale(tabId: string): boolean {
    const connectionId = useTabsStore().findBrowseTab(tabId)?.connectionId;
    return connectionId ? useStaleDataStore().isStale(tabId, tabId, connectionId) : false;
  }

  return {
    runtime,
    isStale,
    load,
    reload,
    descend,
    ascend,
    goToLevel,
    setFilter,
    setFilterOpen,
    selectRow,
    ensureKeyTypes,
    invalidateLevel,
    /** Written by browse/menu.ts's own catch around a row's Delete item. */
    setActionError,
  };
});

registerTabReload('browse', (tabId) => useBrowseViewStore(pinia).reload(tabId));
registerBrowseInvalidate((connectionId, path) =>
  useBrowseViewStore(pinia).invalidateLevel(connectionId, path),
);
