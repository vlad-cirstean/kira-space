import type { KeptList } from '@shared/domain/kept';
import { expect, studioTest as test } from '../../ui/fixtures';
import { openKeptPane } from '../../ui/studio/support/settings';
import { contract } from '../../ui/support/contract';
import { IPC } from '../../ui/support/ipcChannels';
import { settleFonts } from './support/settle';

// P716: kept variables listed in Settings.

test('settings lists the temporary variables', async ({ relaunch }) => {
  const list = contract<KeptList>('kept-vars', 'KeptVarsService.List');
  const now = Date.now();
  const live: KeptList = {
    ...list,
    entries: list.entries.map((e, i) => ({
      ...e,
      createdAt: new Date(now - (i + 1) * 60_000).toISOString(),
      expiresAt: new Date(now + (60 - i) * 60_000).toISOString(),
    })),
  };
  const { window: page } = await relaunch({ control: [{ channel: IPC.keptList, response: live }] });
  await page.setViewportSize({ width: 1400, height: 900 });
  await openKeptPane(page);
  await expect(page.locator('[data-testid="settings-kept-entry"]')).toHaveCount(3);
  await page.mouse.move(0, 0);
  await settleFonts(page);
  await expect(page.locator('[data-testid="settings-dialog"]')).toHaveScreenshot(
    'settings-temp-variables.png',
    { mask: [page.locator('[data-testid="kept-expiry"]')] },
  );
});
