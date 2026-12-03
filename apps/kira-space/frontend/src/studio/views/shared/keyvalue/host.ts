import type { PageSize } from '@shared/domain/tabs';
import { useTabsStore } from '../../../../state/tabs';

// Seam addressing a real KeyValue tab or the browse preview pane (`${tab.id}::preview`) through one
// shape. Real tabs never register; `resolveTabHost` is the fallback.
export interface KeyValueHost {
  /** Tab whose reconnect gate and stale stamp govern this view: itself or the owning browse tab. */
  gateTabId: string;
  connectionId: string | null;
  path: string;
  pageIndex: number;
  pageSize: PageSize;
  patch(p: { pageIndex?: number; pageSize?: PageSize }): void;
}

const registry = new Map<string, () => KeyValueHost | null>();

export function registerKeyValueHost(viewKey: string, host: () => KeyValueHost | null): void {
  registry.set(viewKey, host);
}

export function unregisterKeyValueHost(viewKey: string): void {
  registry.delete(viewKey);
}

// Tab-backed fallback: a viewKey resolving to a real KeyValueTabRecord uses that tab's state, no
// registration.
function resolveTabHost(viewKey: string): KeyValueHost | null {
  const tabsStore = useTabsStore();
  const tab = tabsStore.findKeyValueTab(viewKey);
  if (!tab) return null;
  return {
    gateTabId: viewKey,
    connectionId: tab.connectionId,
    path: tab.path,
    pageIndex: tab.state.pageIndex,
    pageSize: tab.state.pageSize,
    patch: (p) => tabsStore.patchKeyValueTabState(viewKey, p),
  };
}

export function keyValueHost(viewKey: string): KeyValueHost | null {
  return registry.get(viewKey)?.() ?? resolveTabHost(viewKey);
}
