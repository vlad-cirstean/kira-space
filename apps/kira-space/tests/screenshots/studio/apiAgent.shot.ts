import { CAPTURE_LAUNCH, CAPTURE_NOW } from '@workbench/testing/screenshots/capture';
import { expect, test } from '../../ui/fixtures';
import { IPC } from '../../ui/support/ipcChannels';
import { storyBoard } from '../support/buildStory';
import { shoot } from '../support/shoot';
import { storyKeptList } from '../support/storyApi';

// P734: the agent temporary variables in Settings. Run by `bun run screenshots`; output goes to /screenshots/crop.

const t = (id: string) => `[data-testid="${id}"]`;
test('agent api: temporary variables', async ({ relaunch, consoleErrors }) => {
  const { window: win } = await relaunch({
    ...CAPTURE_LAUNCH,
    control: storyBoard([
      { channel: IPC.connectionsList, response: [] },
      { channel: IPC.apiConfigAgentAccess, response: [] },
      { channel: IPC.keptList, response: storyKeptList() },
    ]),
  });
  await win.locator(t('ade-plan')).waitFor();
  await win.click(t('open-settings'));
  await win.click(t('settings-section-Studio MCP variables'));
  await expect(win.locator(t('settings-kept-entry'))).toHaveCount(3);
  await win.clock.setFixedTime(CAPTURE_NOW + 1000);
  await shoot(win, 'studio-temp-variables', consoleErrors);
});
