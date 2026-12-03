import { t } from '@theme/i18n';
import type { TabIconRender, WorkbenchHost } from '@workbench/host';
import { computed } from 'vue';
import { fileIconStyle } from '../repo/fileIcon';
import type { TabRecord } from '../state/tabDomain';
import { TAB_KINDS } from '../state/tabKinds';
import { useTabsStore, WORKBENCH_TAB_SCOPE } from '../state/tabs';
import { visibleWorkspace, type WorkspaceKey } from '../state/workspace';
import { useTabIncognitoStore } from '../studio/state/tabIncognito';
import { TAB_VIEWS } from './tabViews';
import { createTabWindowMove } from './tabWindowMove';

// The WorkbenchHost instance App.vue provides once: `tabBadge` shows a script terminal's run state,
// `tabIndicator` the incognito eye of a database or API tab.
export function createWorkbenchHost(): WorkbenchHost<WorkspaceKey, TabRecord> {
  const tabsStore = useTabsStore();
  const tabIncognitoStore = useTabIncognitoStore();

  return {
    // The active module's workspace: the active repo (or GENERAL_WORKSPACE) in `git` mode, else the
    // module id (see `visibleWorkspace`).
    activeWorkspace: computed(() => visibleWorkspace()),
    tabs: tabsStore,
    kinds: TAB_KINDS,
    views: TAB_VIEWS,
    selectionScope: WORKBENCH_TAB_SCOPE,
    windowMove: createTabWindowMove(),
    // A tab kind's icon() is a codicon name or a `{ filePath }` marker (only 'repo-file'); resolved
    // into TabStrip.vue's two render shapes like fileIconStyle.
    iconFor(tab): TabIconRender {
      const icon = TAB_KINDS[tab.kind].icon(tab);
      return typeof icon === 'string'
        ? { codicon: icon }
        : { fileStyle: fileIconStyle(icon.filePath) };
    },
    railColorFor(tab) {
      return TAB_KINDS[tab.kind].railColor(tab);
    },
    tabBadge(tab) {
      return TAB_KINDS[tab.kind].badge?.(tab) ?? null;
    },
    // The incognito eye glyph, uniform across every database and API kind.
    tabIndicator(tab) {
      return tabIncognitoStore.isIncognito(tab.id)
        ? { icon: 'eye-closed', tooltip: t('studio.tab.incognito.tooltip') }
        : null;
    },
  };
}
