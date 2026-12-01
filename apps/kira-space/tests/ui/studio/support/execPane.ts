import type { Page } from '@playwright/test';
import { defaultSettings } from '../../../../frontend/src/state/settingsDomain';
import { IPC } from '../../support/ipcChannels';
import { openSettings } from './settings';

// Shared by the exec approval and settings specs.

export const execBase = { ...defaultSettings.dbMcp, execTool: true };

export const settingsWith = (dbMcp: object) => ({
  channel: IPC.settingsGetAll,
  response: { ...defaultSettings, dbMcp: { ...execBase, ...dbMcp } },
});

export async function openExecPane(page: Page): Promise<void> {
  await openSettings(page);
  await page.click('[data-testid="settings-section-Studio MCP exec"]');
}
