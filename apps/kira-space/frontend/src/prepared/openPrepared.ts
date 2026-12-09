import type { PreparedItem } from '@shared/domain/prepared';
import { t } from '@theme/i18n';
import type { AutomationsModuleContext } from '@workbench/automations/module';
import { useModeStore } from '../state/mode';
import { useTabsStore } from '../state/tabs';
import { openCurlRequestTab, useImportCurlStore } from '../studio/api/state/curl';

// Opens what an agent prepared in a tab of its module. Nothing connects, sends or runs here: the
// user decides in the opened tab. The openers pick their module's workspace by tab kind, so the
// mode switch only brings the module on screen.
export function openPreparedItem(item: PreparedItem, automations: AutomationsModuleContext): void {
  const mode = useModeStore();
  switch (item.kind) {
    case 'sql': {
      mode.setMode('studio');
      const tabs = useTabsStore();
      const id = tabs.openConsoleTab(item.connectionId, item.path);
      tabs.patchConsoleTabState(id, { text: item.text });
      return;
    }
    case 'curl': {
      mode.setMode('api');
      // The Go shape check makes a parse error rare: show it in the import dialog, text kept.
      if (!openCurlRequestTab(item.text)) useImportCurlStore().openImportCurlDialog(item.text);
      return;
    }
    case 'script': {
      mode.setMode('automations');
      automations.openTerminalTab({
        cwd: automations.defaultCwd(),
        launch: {
          kind: 'shell',
          command: '',
          label: t('workbench.terminal.prepared.tabLabel.label'),
          color: 'none',
          prepared: item.text,
        },
      });
    }
  }
}
