import type { SortSpec } from '@shared/domain/queries';
import { useTabsStore } from '../../state/tabs';

// Leaf-registry inversion for project/ to views/ edges: each state.ts registers at module scope. An
// unregistered kind means a broken import chain, so accessors throw.
export type CommandTabKind = 'data' | 'document' | 'keyvalue' | 'stream' | 'browse';

const reloaders = new Map<CommandTabKind, (tabId: string) => Promise<void>>();

export function registerTabReload(
  kind: CommandTabKind,
  fn: (tabId: string) => Promise<void>,
): void {
  reloaders.set(kind, fn);
}

/** Fire-and-forget, matching today's `void reload*Tab(id)` call sites exactly. */
export function reloadTab(kind: CommandTabKind, tabId: string): void {
  const fn = reloaders.get(kind);
  if (!fn) throw new Error(`viewCommands: no reload registered for tab kind "${kind}"`);
  void fn(tabId);
}

export type CountableKind = 'data' | 'document';

const counters = new Map<CountableKind, (tabId: string) => Promise<void>>();

// Only data and document views have a count reachable from the tree menu.
export function registerTabCount(kind: CountableKind, fn: (tabId: string) => Promise<void>): void {
  counters.set(kind, fn);
}

export function countTab(kind: CountableKind, tabId: string): void {
  const fn = counters.get(kind);
  if (!fn) throw new Error(`viewCommands: no count registered for tab kind "${kind}"`);
  void fn(tabId);
}

// The three views/grid/state.ts operations reached from outside the grid: saved-filter items and
// the column menu's Add-to-projection and Sort-by.
export interface DataQueryCommands {
  setFilter(tabId: string, filter: string | null): Promise<void>;
  setSort(tabId: string, sort: SortSpec | null): Promise<void>;
  setProjection(tabId: string, projection: string[] | null): Promise<void>;
}

let dataQueryCmds: DataQueryCommands | null = null;

export function registerDataQueryCommands(cmds: DataQueryCommands): void {
  dataQueryCmds = cmds;
}

export function dataQueryCommands(): DataQueryCommands {
  if (!dataQueryCmds) throw new Error('viewCommands: data query commands were never registered');
  return dataQueryCmds;
}

// An S3 upload can land in a container the tree does not render; project/ cannot import views/, so
// Browse owns that cache.
let browseInvalidateFn: ((connectionId: string, path: string) => Promise<void>) | null = null;

export function registerBrowseInvalidate(
  fn: (connectionId: string, path: string) => Promise<void>,
): void {
  browseInvalidateFn = fn;
}

/**
 * Fire-and-forget; a no-op, not a throw, when no Browse tab mounted: unlike other kinds, a Browse
 * visit is not guaranteed.
 */
export function browseInvalidate(connectionId: string, path: string): void {
  void browseInvalidateFn?.(connectionId, path);
}

// Renderer page stores outlive engine cache invalidation, so a second tab kept stale rows. Skips
// the mutating tab and gated tabs.
export function reloadTabsForTarget(connectionId: string, path: string, exceptTabId: string): void {
  const tabsStore = useTabsStore();
  for (const tab of tabsStore.tabs) {
    if (tab.id === exceptTabId) continue;
    if (tab.connectionId !== connectionId || tab.path !== path) continue;
    if (!tabsStore.isHydrated(tab.id)) continue;
    switch (tab.kind) {
      case 'data':
      case 'document':
      case 'keyvalue':
      case 'stream':
        reloadTab(tab.kind, tab.id);
        break;
      default:
        break;
    }
  }
}
