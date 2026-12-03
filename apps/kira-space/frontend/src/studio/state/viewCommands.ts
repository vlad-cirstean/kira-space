import type { SortSpec } from '@shared/domain/queries';
import { useTabsStore } from '../../state/tabs';

// The leaf-registry inversion state/tabRuntime.ts uses, for the six project/ -> views/ edges
// (ProjectTree.vue's four reload imports, menus.ts's runCount/runDocumentCount/setFilter/
// setProjection/setSort). Each view's state.ts registers at module scope, and main.ts reaches every
// one by static imports (main.ts -> App.vue -> WorkbenchShell.vue -> MainView.vue -> *View.vue ->
// ./state), so the registry is populated before first render. Unlike shortcuts/commands.ts's no-op
// (mount-scoped, legitimately empty), an unregistered kind here means that chain broke, so the
// accessors throw.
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

// Only the data and document views have a row/document count reachable from the tree menu.
export function registerTabCount(kind: CountableKind, fn: (tabId: string) => Promise<void>): void {
  counters.set(kind, fn);
}

export function countTab(kind: CountableKind, tabId: string): void {
  const fn = counters.get(kind);
  if (!fn) throw new Error(`viewCommands: no count registered for tab kind "${kind}"`);
  void fn(tabId);
}

// The three views/grid/state.ts operations reached from outside the grid module: project/menus.ts's
// saved-filter items, and the column-menu's Add-to-projection / Sort-by items.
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

// An S3 upload can land in a container the project tree does not render (a bucket's prefix level).
// project/ must not import views/, so UploadObjectDialog.vue calls this; the Browse view owns that
// level's cache.
let browseInvalidateFn: ((connectionId: string, path: string) => Promise<void>) | null = null;

export function registerBrowseInvalidate(
  fn: (connectionId: string, path: string) => Promise<void>,
): void {
  browseInvalidateFn = fn;
}

/** Fire-and-forget. A no-op (not a throw) when no Browse tab ever mounted: unlike every tab kind's
 *  state.ts, a Browse tab visiting the container is not guaranteed. */
export function browseInvalidate(connectionId: string, path: string): void {
  void browseInvalidateFn?.(connectionId, path);
}

// The engine's cache.invalidateAfterMutation (engine/data.ts) invalidates L2 on a local mutation
// to the same target, but renderer per-tab page stores are not: a second tab on the same
// (connectionId, path) kept rendering rows a sibling had deleted or edited. Skips the mutating tab
// (its caller reloads it with the pages-only scope; a second reload would double it) and tabs still
// behind the reconnect gate (no page to correct; they load fresh when pressed). Only the four kinds
// a mutation targets: a Browse tab's path is a container, never a mutation's (connectionId, path).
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
