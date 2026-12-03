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

// One level, loaded by a single `treeChildren` call; `nodes` is what `children(level)` returned,
// nothing to page.
interface BrowseViewRuntime {
  status: 'idle' | 'loading' | 'error';
  error: { code: string; message: string } | null;
  /**
   * The last action (delete) that failed, verbatim from the server; `error` is for a failed load.
   * Cleared by the next success.
   */
  actionError: string | null;
  nodes: TreeNode[];
  /** This level's listing stopped at the adapter's round budget; Refresh is the only retry. */
  truncated: boolean;
  /** Substring filter over `nodes`, runtime-only. */
  filter: string;
  /** Filter bar visibility; kept so a tab switch does not hide an active filter. */
  filterOpen: boolean;
  /** Path of the row holding the roving tab stop. */
  selected: string | null;
  /**
   * Monotonic per tab: `load()` drops its result if a newer load started, the guard other views
   * keep as `opId`.
   */
  loadSeq: number;
  /**
   * The value pane's pager position, backing the `${tabId}::preview` KeyValueHost. Reset to page 0
   * on every selection.
   */
  previewPageIndex: number;
  previewPageSize: PageSize;
  /**
   * Redis key path to TYPE, filled for on-screen paths only (a level can hold 200 000 keys);
   * `markRaw`'d, cleared on level change.
   */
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

  /**
   * The level a tab shows: `''` means the tab's container path, so fresh and restored tabs agree.
   */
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
      // A level can hold 200 000 TreeNodes and `nodes` is replaced wholesale: markRaw avoids
      // proxying each, as project/state/tree.ts's `children` does.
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
      // levelPath already advanced: keeping the old nodes would attribute a listing to the wrong
      // level and aim a Delete at it.
      rt.nodes = [];
    }
  }

  async function reload(tabId: string): Promise<void> {
    await load(tabId, { refresh: true });
  }

  // Normalizes `level` to `''` at the tab's own container path, so descending and returning looks
  // like never leaving.
  async function setLevel(tabId: string, level: string): Promise<void> {
    const tab = useTabsStore().findBrowseTab(tabId);
    if (!tab) return;
    // A level change clears `filter`/`selected`: a stale filter would hide the new children,
    // `selected` could point at another level.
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

  /** One level shallower; a no-op at the tab's container. */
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
    // A new selection previews another value: pager restarts at page 0.
    if (rt.selected !== path) rt.previewPageIndex = 0;
    rt.selected = path;
  }

  // Paths with a treeKeyTypes call in flight, per tab; a dedupe guard only. Cleared with `runtime`
  // and on level change.
  const pendingKeyTypePaths: Record<string, Set<string>> = {};

  // Cap on ensureKeyTypes itself, so no caller can turn it into a whole-level fetch.
  const KEY_TYPES_BATCH_LIMIT = 200;

  // Fetches redis TYPE for `paths` not known or in flight; the in-flight set plus loadSeq guard
  // interact.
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
    // Tagged with loadSeq: a batch resolving after a level change writes nothing.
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
      // A failed batch is silent: a decorative badge must never raise the error strip a failed
      // listing owns.
      for (const p of batch) pending.delete(p);
    }
  }

  // Tells a live Browse tab its level may be stale after an upload/delete, without project/
  // importing views/.
  async function invalidateLevel(connectionId: string, path: string): Promise<void> {
    for (const tabId of Object.keys(runtime)) {
      const tab = useTabsStore().findBrowseTab(tabId);
      if (!tab || tab.connectionId !== connectionId) continue;
      if (currentLevel(tabId) !== path) continue;
      await load(tabId, { refresh: true });
    }
  }

  /** Shown level is stale: connection gone or relisted under another session. */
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
    /** Written by browse/menu.ts's catch around a row Delete. */
    setActionError,
  };
});

registerTabReload('browse', (tabId) => useBrowseViewStore(pinia).reload(tabId));
registerBrowseInvalidate((connectionId, path) =>
  useBrowseViewStore(pinia).invalidateLevel(connectionId, path),
);
