import type { UiPage } from '@workbench/testing/ui/driver/api';
import { defaultSettings } from '../../../../frontend/src/state/settingsDomain';
import { IPC } from '../../support/ipcChannels';
import { openSettings } from './settings';

export const execBase = { ...defaultSettings.dbMcp, execTool: true };

export const settingsWith = (dbMcp: object) => ({
  channel: IPC.settingsGetAll,
  response: { ...defaultSettings, dbMcp: { ...execBase, ...dbMcp } },
});

export async function openExecPane(page: UiPage): Promise<void> {
  await openSettings(page);
  await page.click('[data-testid="settings-section-Studio MCP exec"]');
}
