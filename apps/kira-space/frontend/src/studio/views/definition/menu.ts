import { t } from '@theme/i18n';
import { copyOrReportError } from '@workbench/behaviour/clipboard';
import { announceApp } from '@workbench/behaviour/liveRegion';
import type { MenuItem } from '@workbench/state/contextMenu';
import { useTabsStore } from '../../../state/tabs';
import { visibleWorkspace } from '../../../state/workspace';
import { dataQueryCommands } from '../../state/viewCommands';

// The Columns section reuses the tree's column-row items but has the table path directly (`tab.path`), so no `pathParent()`.
function targetTabForTable(connectionId: string, tablePath: string): string | null {
  const tabs = useTabsStore();
  const activeId = tabs.activeIdByWorkspace[visibleWorkspace()];
  const active = tabs.tabs.find((tab) => tab.id === activeId);
  // This menu lives in the Definition view only, so `active` is the table's definition tab, not its data tab; matching connectionId/path alone would hit it and silently no-op the patch (patchDataTabState writes only 'data' records).
  if (
    active &&
    active.kind === 'data' &&
    active.connectionId === connectionId &&
    active.path === tablePath
  ) {
    return active.id;
  }
  return tabs.openDataTab(connectionId, tablePath)?.id ?? null;
}

// Pure half of "Add to projection". `currentProjection === null` means every column is shown, so the column is already in: return null for "no update", never "set projection to null".
// The old `current ? [...current, columnName] : [columnName]` replaced "everything" with one column, which read as data loss.
export function nextProjectionAfterAddingColumn(
  currentProjection: string[] | null,
  columnName: string,
): string[] | null {
  if (currentProjection === null || currentProjection.includes(columnName)) return null;
  return [...currentProjection, columnName];
}

export function columnsSectionMenu(
  connectionId: string,
  tablePath: string,
  columnName: string,
  onCopyError: (message: string) => void,
): MenuItem[] {
  return [
    {
      type: 'item',
      id: 'copy-name',
      label: t('common.action.copyName.label'),
      icon: 'copy',
      run: () =>
        copyOrReportError(columnName, onCopyError, () =>
          announceApp(t('common.copy.copiedName.announce')),
        ),
    },
    {
      type: 'item',
      id: 'add-to-projection',
      label: t('studio.definition.menu.addToProjection.label'),
      icon: 'list-selection',
      run: () => {
        const tabId = targetTabForTable(connectionId, tablePath);
        if (tabId === null) return;
        const tab = useTabsStore().findDataTab(tabId);
        const next = nextProjectionAfterAddingColumn(tab?.state.projection ?? null, columnName);
        if (next === null) return;
        void dataQueryCommands().setProjection(tabId, next);
      },
    },
    {
      type: 'item',
      id: 'sort-by',
      label: t('studio.definition.menu.sortBy.label'),
      icon: 'sort-precedence',
      run: () => {
        const tabId = targetTabForTable(connectionId, tablePath);
        if (tabId === null) return;
        void dataQueryCommands().setSort(tabId, {
          kind: 'structured',
          terms: [{ column: columnName, direction: 'asc' }],
        });
      },
    },
  ];
}
