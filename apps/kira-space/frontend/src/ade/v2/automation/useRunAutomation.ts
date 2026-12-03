import { t } from '@theme/i18n';
import { useScriptRunDialogStore } from '@workbench/automations/run/runDialog';
import { useScriptTabs } from '@workbench/automations/scriptTabs';
import type { MenuItem } from '@workbench/state/contextMenu';
import { useCustomScriptsStore } from '../../../state/customScripts';
import { automationItems } from './automationItems';

export function useRunAutomation() {
  const scripts = useCustomScriptsStore();
  const dialog = useScriptRunDialogStore();
  const tabs = useScriptTabs();

  function start(scriptId: string, taskId: string, branchId = ''): void {
    if (scriptId === '' || tabs.focusLive({ scriptId, taskId, branchId })) return;
    dialog.open({ scriptId, taskId, branchId, from: 'ade' });
  }

  function menuItems(taskId: string, branchId = ''): MenuItem[] {
    return automationItems(scripts.records).map((it) => ({
      type: 'item',
      id: it.id,
      label: it.label,
      icon: it.icon,
      disabled: it.disabled,
      run: () => start(it.cmd.kind === 'automation' ? it.cmd.scriptId : '', taskId, branchId),
    }));
  }

  function submenu(taskId: string, branchId = ''): MenuItem {
    return {
      type: 'submenu',
      id: 'ade-automation-menu',
      label: t('space.ade.board.taskMenu.runAutomation.label'),
      items: menuItems(taskId, branchId),
    };
  }

  return { start, menuItems, submenu, items: () => automationItems(scripts.records) };
}
