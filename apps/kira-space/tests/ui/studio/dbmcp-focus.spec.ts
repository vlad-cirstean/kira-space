import { expect } from '@workbench/testing/ui/driver/expect';
import { defaultSettings } from '../../support/appConstants';
import { studioTest as test } from '../fixtures';
import { contract } from '../support/contract';
import { IPC } from '../support/ipcChannels';
import { openSettings } from './support/settings';

// Contract dbmcp-focus; backend half dbmcpflow TestDbMcpApprovalFocus raises the window per
// approval stage until this switch is off.
test('contract: the focus switch is on by default and sends the settings patch', async ({
  relaunch,
}) => {
  const args = contract<unknown>('dbmcp-focus', 'args:SettingsService.Set');
  const { window: page, control } = await relaunch({
    control: [
      {
        channel: IPC.settingsSet,
        response: {
          ...defaultSettings,
          dbMcp: { ...defaultSettings.dbMcp, focusOnApproval: false },
        },
      },
    ],
  });
  await openSettings(page);
  await page.click('[data-testid="settings-section-Studio MCP"]');
  await expect(page.locator('[data-testid="settings-db-mcp-focus"]')).toBeChecked();
  await page.click('[data-testid="settings-db-mcp-focus"]');
  await expect
    .poll(() => control.log().find((e) => e.channel === IPC.settingsSet)?.args)
    .toEqual(args);
  await expect(page.locator('[data-testid="settings-db-mcp-focus"]')).not.toBeChecked();
});
