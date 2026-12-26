// The API module's front door. No committed picture.
import { expect, look, studioTest as test } from '../ui/fixtures';
import { modeTab } from '../ui/studio/support/apiMode';
import { IPC } from '../ui/support/ipcChannels';

test('api start', async ({ relaunch }) => {
  const { window: page } = await relaunch({
    control: [{ channel: IPC.connectionsList, response: [] }],
  });
  await modeTab(page, 'api').click();
  await expect(page.locator('[data-testid="api-start"]')).toBeVisible();
  await look(page, 'api-start.png', { picture: false });
});
